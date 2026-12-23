import AVFoundation
import AudioToolbox
import CAudioCurveDSP
import Synchronization
import AudioCurveCore

public final class AudioCurveAudioUnit: AUAudioUnit {
    private var inputBus: AUAudioUnitBus
    private var outputBus: AUAudioUnitBus
    private var inputBusArray: AUAudioUnitBusArray!
    private var outputBusArray: AUAudioUnitBusArray!
    /// Stable heap state read by the render block. The block captures only this pointer,
    /// so hosts may cache the block across allocate/deallocate cycles.
    private struct RenderState {
        var kernel: OpaquePointer?
        var maxFrames: UInt32 = 0
        var scratch: UnsafeMutablePointer<Float>
    }
    private static let maxSupportedFrames = 16384
    private static let maxChannels = 2
    private let state: UnsafeMutablePointer<RenderState>
    /// Set by `deinit` once `state` is freed. Stored properties outlive the `deinit` body.
    private var isTornDown = false
    /// Host reset request. Set by `reset()` on any thread (release), consumed by the render
    /// block (acquire exchange), which alone may touch the kernel's DSP state. Kept outside
    /// `RenderState` because `Atomic` is noncopyable; allocated once, stable for the AU's life.
    private let resetRequested: UnsafeMutablePointer<Atomic<Bool>>
    /// Host bypass request. Written by `shouldBypassEffect` on any thread, read once per render
    /// and handed to the kernel, which crossfades to the latency-compensated input. Same
    /// lifetime as `resetRequested`.
    private let bypassRequested: UnsafeMutablePointer<Atomic<Bool>>
    /// Parameter changes scheduled by the host, from the render block to the main queue.
    private let scheduled = ParameterEventQueue()

    /// Guards `model`, `_profile`, `_sourceID`, `latestParams` and every control-side use of `state.kernel`
    /// (set_params / meters / free). Never taken on the render thread.
    private let lock = NSLock()
    private var model = ParamValues()
    private var _profile: HearingProfile?
    private var _sourceID: UUID?
    private var latestParams = ac_params()

    /// Saved profile versions and the autosaved working copy (shared on disk across plugin instances).
    public let store = AudioCurveAudioUnit.storeFactory()
    /// Where `store` comes from. The tests set it, before they create an AU, to a folder of their own.
    nonisolated(unsafe) static var storeFactory: () -> ProfileStore = ProfileStore.standard
    /// The saved version the current profile was loaded from / last saved to. Any thread.
    public var sourceID: UUID? { lock.lock(); defer { lock.unlock() }; return _sourceID }
    private var pendingSave: DispatchWorkItem?
    private static let autosaveDelay: TimeInterval = 0.5

    /// Watches the system output device once started (never during init: hosts such as
    /// SoundSource create the AU while they reconfigure the audio route, and a synchronous
    /// Core Audio HAL call then can stall instantiation until the host gives up).
    /// Processing is on only for the outputs in `activeOutputs`. Main thread only.
    private var outputs: OutputDeviceMonitor?
    private var heartbeatTimer: Timer?
    /// UID of the system output device as last read by the monitor (nil = not known yet).
    private var currentOutputUID: String?
    /// Output devices processing is enabled for (empty = all). Main thread only; shared on disk.
    public private(set) var activeOutputs = ActiveOutputs()
    /// Profile and level settings per output. Main thread only; shared on disk. The app acts on
    /// them; the plugin only shows and edits them.
    public private(set) var assignments = OutputAssignments()
    /// Called on the main queue after the output device or the active-output selection changed.
    public var onOutputsChange: (@MainActor () -> Void)?
    /// Called on the main queue after `assignments` changed.
    public var onAssignmentsChange: (@MainActor () -> Void)?

    /// Called on the main queue after the profile, or a restored profile's source, changed (not
    /// called when the new value equals the current one).
    public var onProfileChange: (@MainActor (HearingProfile?) -> Void)?

    public override init(componentDescription: AudioComponentDescription,
                         options: AudioComponentInstantiationOptions = []) throws {
        let format = AVAudioFormat(standardFormatWithSampleRate: 48000, channels: 2)!
        let scratch = UnsafeMutablePointer<Float>.allocate(capacity: Self.maxSupportedFrames * Self.maxChannels)
        scratch.initialize(repeating: 0, count: Self.maxSupportedFrames * Self.maxChannels)
        state = .allocate(capacity: 1)
        state.initialize(to: RenderState(kernel: nil, maxFrames: 0, scratch: scratch))
        resetRequested = .allocate(capacity: 1)
        resetRequested.initialize(to: Atomic(false))
        bypassRequested = .allocate(capacity: 1)
        bypassRequested.initialize(to: Atomic(false))
        inputBus = try AUAudioUnitBus(format: format)
        outputBus = try AUAudioUnitBus(format: format)
        try super.init(componentDescription: componentDescription, options: options)
        inputBusArray = AUAudioUnitBusArray(audioUnit: self, busType: .input, busses: [inputBus])
        outputBusArray = AUAudioUnitBusArray(audioUnit: self, busType: .output, busses: [outputBus])
        maximumFramesToRender = 4096
        latestParams = FittingRule.params(profile: nil, strength: model.strength / 100, tone: model.tone / 100, mpoDBFS: model.mpo,
                                          outputGainDB: model.outputGain, mode: .auto)
        installParameterTree()
        scheduled.onChange = { [weak self] address, value in self?.setParameter(address, value) }
        activeOutputs = store.loadActiveOutputs()
        assignments = store.loadAssignments()
        // Start device monitoring after init has returned, off the host's instantiation path.
        let start = MainBox(f: { [weak self] in self?.startOutputMonitoring() })
        DispatchQueue.main.async { start.f() }
        if let copy = store.loadWorkingCopy() {
            _profile = copy.profile
            _sourceID = copy.sourceID
            recompute()
        }
    }

    private func installParameterTree() {
        let tree = Parameters.makeTree()
        tree.implementorValueObserver = { [weak self] param, value in
            guard let self, let a = ParamAddress(rawValue: param.address) else { return }
            self.lock.lock(); self.model[a] = Double(value); self.lock.unlock()
            self.recomputeOnMain()
        }
        tree.implementorValueProvider = { [weak self] param in
            guard let self, let a = ParamAddress(rawValue: param.address) else { return param.value }
            self.lock.lock(); defer { self.lock.unlock() }
            return AUValue(self.model[a])
        }
        parameterTree = tree
    }

    // MARK: Profile / parameters

    /// Thread-safe. Setting recomputes and pushes to the kernel on the main queue.
    public var profile: HearingProfile? {
        get { lock.lock(); defer { lock.unlock() }; return _profile }
        set {
            lock.lock()
            let changed = _profile != newValue
            _profile = newValue
            lock.unlock()
            if changed { profileChanged(newValue) }
        }
    }

    /// The profile and the saved version it belongs to, read together. Any thread.
    private var workingCopy: WorkingCopy? {
        lock.lock(); defer { lock.unlock() }
        return _profile.map { WorkingCopy(profile: $0, sourceID: _sourceID) }
    }

    /// Replaces both at once, so that no reader sees the new profile with the old source. Any thread.
    private func adopt(_ w: WorkingCopy) {
        lock.lock()
        let changed = _profile != w.profile || _sourceID != w.sourceID
        _profile = w.profile
        _sourceID = w.sourceID
        lock.unlock()
        if changed { profileChanged(w.profile) }
    }

    private func profileChanged(_ p: HearingProfile?) {
        Self.onMain { [self] in
            recompute()
            scheduleAutosave()
            let cb = onProfileChange
            MainActor.assumeIsolated { cb?(p) }
        }
    }

    /// Records which saved version the profile belongs to and autosaves. Main thread only.
    public func setSource(_ id: UUID?) {
        lock.lock()
        let changed = _sourceID != id
        _sourceID = id
        lock.unlock()
        if changed { scheduleAutosave() }
    }

    /// Debounced write of the working copy; runs on the main queue. A nil profile is never written.
    private func scheduleAutosave() {
        pendingSave?.cancel()
        pendingSave = nil
        guard profile != nil else { return }
        let item = DispatchWorkItem { [weak self] in
            guard let self else { return }
            self.pendingSave = nil
            self.writeWorkingCopy()
        }
        pendingSave = item
        DispatchQueue.main.asyncAfter(deadline: .now() + Self.autosaveDelay, execute: item)
    }

    private func writeWorkingCopy() {
        guard let w = workingCopy else { return }
        store.saveWorkingCopy(w)
    }

    /// Goes through the parameter tree so hosts see the change. Pass the UI's own observer token as
    /// `originator` to keep that observer from being notified about its own write.
    public func setParameter(_ a: ParamAddress, _ value: AUValue, originator: AUParameterObserverToken? = nil) {
        parameterTree?.parameter(withAddress: a.rawValue)?.setValue(value, originator: originator)
    }

    public func readMeters() -> ac_meters {
        var m = ac_meters()
        lock.lock(); defer { lock.unlock() }
        if let k = state.pointee.kernel { ac_kernel_read_meters(k, &m) } else {
            m.in_rms_db = (-120, -120); m.in_peak_db = (-120, -120)
            m.out_rms_db = (-120, -120); m.out_peak_db = (-120, -120)
        }
        return m
    }

    public func readSpectrum() -> ac_spectrum? {
        lock.lock(); defer { lock.unlock() }
        guard let k = state.pointee.kernel else { return nil }
        var s = ac_spectrum()
        ac_kernel_read_spectrum(k, &s)
        return s
    }

    private struct MainBox: @unchecked Sendable { let f: () -> Void }
    private static func onMain(_ f: @escaping () -> Void) {
        if Thread.isMainThread { f() } else {
            let box = MainBox(f: f)
            DispatchQueue.main.async { box.f() }
        }
    }

    private func recomputeOnMain() { Self.onMain { [self] in recompute() } }

    private func startOutputMonitoring() {
        guard outputs == nil else { return }
        startHeartbeat()
        let monitor = OutputDeviceMonitor()
        monitor.onChange = { [weak self] in self?.outputDeviceChanged() }
        outputs = monitor
        outputDeviceChanged()
    }

    private func outputDeviceChanged() {
        currentOutputUID = outputs?.current?.uid
        recompute()
        let cb = onOutputsChange
        MainActor.assumeIsolated { cb?() }
    }

    // MARK: Heartbeat

    private func startHeartbeat() {
        store.pruneHeartbeats(now: Date())
        writeHeartbeat()
        let beat = MainBox(f: { [weak self] in self?.writeHeartbeat() })
        let t = Timer(timeInterval: InstanceHeartbeat.interval, repeats: true) { _ in beat.f() }
        RunLoop.main.add(t, forMode: .common)
        heartbeatTimer = t
    }

    private func writeHeartbeat() {
        // A plugin cannot see which host it runs in.
        store.writeHeartbeat(InstanceHeartbeat(pid: getpid(), hostBundleID: "unknown",
                                               active: isProcessingActive, time: Date()))
    }

    // MARK: Profile per output

    /// Assigns a saved profile to an output (nil removes the assignment) and saves. A new
    /// assignment copies the current level settings. Main thread only.
    public func assign(_ d: OutputDevice, profile id: UUID?) {
        var a = assignments
        if let id {
            a.assign(d, profile: id, levels: a.assignment(d.uid)?.levels ?? currentLevels)
        } else {
            a.byUID[d.uid] = nil
        }
        setAssignments(a)
    }

    private var currentLevels: LevelSettings {
        lock.lock(); defer { lock.unlock() }
        return model.levels
    }

    /// Prunes references to deleted profiles, saves and notifies. Main thread only.
    private func setAssignments(_ a: OutputAssignments) {
        var a = a
        a.prune(existing: Set(store.list().map(\.id)))
        store.saveAssignments(a)
        guard a != assignments else { return }
        assignments = a
        let cb = onAssignmentsChange
        MainActor.assumeIsolated { cb?() }
    }

    /// Makes a saved profile the current one. Returns false if it does not exist. Main thread only.
    @discardableResult
    public func loadSaved(id: UUID) -> Bool {
        guard let saved = store.saved(id: id) else { return false }
        adopt(WorkingCopy(profile: saved.profile, sourceID: id))
        return true
    }

    /// The system output device and all output devices (empty until monitoring has started). Main thread only.
    public var currentOutput: OutputDevice? { outputs?.current }
    public var availableOutputs: [OutputDevice] { outputs?.available ?? [] }

    /// Is processing on for the current output device? Main thread only. Unknown output → on.
    public var isProcessingActive: Bool { activeOutputs.isActive(currentUID: currentOutputUID) }

    /// Changes which outputs processing is enabled for, saves it and applies it. Main thread only.
    public func setActiveOutputs(_ a: ActiveOutputs) {
        activeOutputs = a
        store.saveActiveOutputs(a)
        recompute()
        let cb = onOutputsChange
        MainActor.assumeIsolated { cb?() }
    }

    /// Picks up a selection another plugin instance saved. Main thread only.
    public func reloadActiveOutputs() {
        let a = store.loadActiveOutputs()
        guard a != activeOutputs else { return }
        activeOutputs = a
        recompute()
    }

    /// Always runs on the main queue, so `ac_kernel_set_params` has a single writer thread.
    private func recompute() {
        let active = isProcessingActive
        lock.lock(); defer { lock.unlock() }
        let p = FittingRule.params(profile: _profile, strength: model.strength / 100, tone: model.tone / 100,
                                   softenS: model.softenS / 100, mpoDBFS: model.mpo,
                                   outputGainDB: model.outputGain,
                                   mode: CompressionMode(rawValue: model.mode) ?? .auto,
                                   compression: model.compression != 0, limiter: model.limiter != 0,
                                   inputGainDB: model.inputGain, active: active)
        latestParams = p
        if let k = state.pointee.kernel { withUnsafePointer(to: p) { ac_kernel_set_params(k, $0) } }
    }

    public override var fullState: [String: Any]? {
        get {
            var d = super.fullState ?? [:]
            let w = workingCopy
            d[PluginState.key] = PluginState(version: PluginState.currentVersion, profile: w?.profile,
                                             sourceID: w?.sourceID).encoded()
            return d
        }
        set {
            super.fullState = newValue
            let st = PluginState.decode(newValue?[PluginState.key] as? Data)
            if let w = PluginState.resolve(host: st, current: workingCopy, exists: { store.saved(id: $0) != nil }) {
                adopt(w)
            }
        }
    }

    public override func shouldChange(to format: AVAudioFormat, for bus: AUAudioUnitBus) -> Bool {
        format.channelCount == 2 && format.commonFormat == .pcmFormatFloat32 && !format.isInterleaved
    }

    deinit {
        heartbeatTimer?.invalidate()
        store.removeHeartbeat(pid: getpid())
        // Flush an autosave that was still waiting out its debounce (one small file write).
        if let item = pendingSave, !item.isCancelled { item.cancel(); writeWorkingCopy() }
        // No KVO notifications during deinit; free the kernel directly. `AUAudioUnit`'s own dealloc
        // runs after this body and calls `deallocateRenderResources()` if the host never did.
        isTornDown = true
        if let k = state.pointee.kernel { ac_kernel_free(k) }
        state.pointee.kernel = nil
        state.pointee.scratch.deallocate()
        state.deallocate()
        resetRequested.deinitialize(count: 1)
        resetRequested.deallocate()
        bypassRequested.deinitialize(count: 1)
        bypassRequested.deallocate()
    }

    public override var inputBusses: AUAudioUnitBusArray { inputBusArray }
    public override var outputBusses: AUAudioUnitBusArray { outputBusArray }

    public override var latency: TimeInterval {
        lock.lock(); defer { lock.unlock() }
        guard let k = state.pointee.kernel else { return 0 }
        return Double(ac_kernel_latency_frames(k)) / outputBus.format.sampleRate
    }

    public override var shouldBypassEffect: Bool {
        get { bypassRequested.pointee.load(ordering: .relaxed) }
        set { bypassRequested.pointee.store(newValue, ordering: .relaxed) }
    }

    /// Clears envelopes and filter/delay state. Called by hosts outside render.
    public override func reset() {
        super.reset()
        // The kernel needs single-thread access; the render block performs the reset.
        resetRequested.pointee.store(true, ordering: .releasing)
    }

    public override var tailTime: TimeInterval { 0.1 }

    public override var channelCapabilities: [NSNumber]? { [2, 2] }

    private func releaseResources() {
        willChangeValue(forKey: "latency")
        lock.lock()
        state.pointee.maxFrames = 0          // cached render blocks now fail closed
        let k = state.pointee.kernel
        state.pointee.kernel = nil
        lock.unlock()
        if let k { ac_kernel_free(k) }
        didChangeValue(forKey: "latency")
    }

    public override func allocateRenderResources() throws {
        let fmt = outputBus.format
        guard inputBus.format.sampleRate == fmt.sampleRate,
              fmt.channelCount == 2, fmt.commonFormat == .pcmFormatFloat32, !fmt.isInterleaved,
              Int(maximumFramesToRender) <= Self.maxSupportedFrames else {
            throw NSError(domain: NSOSStatusErrorDomain, code: Int(kAudioUnitErr_FormatNotSupported))
        }
        try super.allocateRenderResources()
        releaseResources()
        // allocate never runs concurrently with render, but may run on any thread; the lock
        // serialises it against recompute()'s set_params on the main queue.
        guard let k = ac_kernel_new(fmt.sampleRate, maximumFramesToRender) else {
            super.deallocateRenderResources()
            throw NSError(domain: NSOSStatusErrorDomain, code: Int(kAudioUnitErr_FailedInitialization))
        }
        willChangeValue(forKey: "latency")
        lock.lock()
        withUnsafePointer(to: latestParams) { ac_kernel_set_params(k, $0) }
        state.pointee.maxFrames = maximumFramesToRender
        state.pointee.kernel = k             // published only once fully set up
        lock.unlock()
        didChangeValue(forKey: "latency")
    }

    public override func deallocateRenderResources() {
        if !isTornDown { releaseResources() }
        super.deallocateRenderResources()
    }

    public override var internalRenderBlock: AUInternalRenderBlock {
        let state = self.state
        let resetRequested = self.resetRequested
        let bypassRequested = self.bypassRequested
        let scheduled = self.scheduled
        let stride = Self.maxSupportedFrames
        return { _, timestamp, frameCount, _, outputData, events, pullInputBlock in
            scheduled.push(events)
            let kernel = state.pointee.kernel
            guard frameCount <= state.pointee.maxFrames else { return kAudioUnitErr_TooManyFramesToProcess }
            guard let pull = pullInputBlock else { return kAudioUnitErr_NoConnection }
            let abl = UnsafeMutableAudioBufferListPointer(outputData)
            for i in 0..<abl.count where abl[i].mData == nil {
                // Host passed no buffer: render into the stable internal scratch (stereo max).
                abl[i].mData = UnsafeMutableRawPointer(state.pointee.scratch + min(i, 1) * stride)
                abl[i].mDataByteSize = frameCount * UInt32(MemoryLayout<Float>.size)
            }
            var flags = AudioUnitRenderActionFlags()
            let err = pull(&flags, timestamp, frameCount, 0, outputData)
            // The kernel keeps running in bypass: it crossfades to the input delayed by the
            // reported latency, so the timing never jumps and no reset is needed on return.
            let bypass = bypassRequested.pointee.load(ordering: .relaxed)
            if resetRequested.pointee.exchange(false, ordering: .acquiring), let kernel { ac_kernel_reset(kernel) }
            if err == noErr, let kernel, abl.count >= 2,
               let l = abl[0].mData, let r = abl[1].mData {
                ac_kernel_set_bypass(kernel, bypass ? 1 : 0)
                ac_kernel_process(kernel, l.assumingMemoryBound(to: Float.self),
                                  r.assumingMemoryBound(to: Float.self), frameCount)
            } else if bypass && err == noErr {
                // Bypass without a kernel (latency then reports 0): the pulled input as is.
            } else {
                // No kernel, no input or an unexpected layout: silence, never unprotected sound.
                for i in 0..<abl.count {
                    if let d = abl[i].mData { memset(d, 0, Int(abl[i].mDataByteSize)) }
                }
            }
            return err
        }
    }
}
