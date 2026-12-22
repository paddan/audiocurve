// Tests of the Audio Unit, built with its sources into one program (`make test-au`). It renders in
// memory, so nothing is played, and keeps its profiles in a temporary folder. Exits with 1 when a
// test fails. An argument runs only the tests whose name contains it.

import AudioCurveCore
import AudioToolbox
import AVFoundation
import Foundation
import Synchronization

struct Failure: Error { let text: String }

func expect(_ ok: Bool, _ what: @autoclosure () -> String, line: Int = #line) throws {
    if !ok { throw Failure(text: "line \(line): \(what())") }
}

func expectNear(_ a: Double, _ b: Double, _ tolerance: Double, _ what: String, line: Int = #line) throws {
    try expect(abs(a - b) <= tolerance, "\(what) is \(a), not \(b) ± \(tolerance)", line: line)
}

/// A host: an AU with a store of its own, fed a quiet 1 kHz sine.
@MainActor
final class Host {
    static let rate = 48_000.0
    static let frames = 512

    let root: URL
    let store: ProfileStore
    private(set) var au: AudioCurveAudioUnit!
    private let buffer: AVAudioPCMBuffer
    private var time = 0

    /// `prepare` fills the store before the AU reads it.
    init(prepare: (ProfileStore) throws -> Void = { _ in }) throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("audiocurve-au-\(UUID().uuidString)")
        let store = ProfileStore(root: root)
        self.root = root
        self.store = store
        let format = AVAudioFormat(standardFormatWithSampleRate: Self.rate, channels: 2)!
        buffer = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: AVAudioFrameCount(Self.frames))!
        buffer.frameLength = buffer.frameCapacity
        try prepare(store)
        AudioCurveAudioUnit.storeFactory = { store }
        au = try AudioCurveAudioUnit(componentDescription: AudioComponentDescription(
            componentType: kAudioUnitType_Effect, componentSubType: 0x74657374 /* test */,
            componentManufacturer: 0x74657374, componentFlags: 0, componentFlagsMask: 0))
        Self.runMain()   // what the AU put off until after its init
    }

    deinit { try? FileManager.default.removeItem(at: root) }

    /// Lets the main queue run what has been sent to it.
    static func runMain(_ seconds: TimeInterval = 0.02) {
        RunLoop.main.run(until: Date(timeIntervalSinceNow: seconds))
    }

    func start() throws {
        au.maximumFramesToRender = AUAudioFrameCount(Self.frames)
        try au.allocateRenderResources()
    }

    /// Renders `blocks` blocks and returns the gain (dB) over the last three, 32 periods of the sine.
    @discardableResult
    func render(_ blocks: Int) throws -> Double {
        let block = au.renderBlock
        var input = 0.0, output = 0.0
        for i in 0..<blocks {
            let start = time
            let pull: AURenderPullInputBlock = { _, _, count, _, data in
                let list = UnsafeMutableAudioBufferListPointer(data)
                for n in 0..<Int(count) {
                    let v = Host.sine(start + n)
                    for b in list { b.mData!.assumingMemoryBound(to: Float.self)[n] = v }
                }
                return noErr
            }
            var stamp = AudioTimeStamp()
            stamp.mSampleTime = Double(start)
            stamp.mFlags = .sampleTimeValid
            var flags = AudioUnitRenderActionFlags()
            let status = block(&flags, &stamp, AUAudioFrameCount(Self.frames), 0, buffer.mutableAudioBufferList, pull)
            try expect(status == noErr, "rendering failed with \(status)")
            if i >= blocks - 3 {
                for n in 0..<Self.frames {
                    let x = Double(Self.sine(start + n)), y = Double(buffer.floatChannelData![0][n])
                    input += x * x
                    output += y * y
                }
            }
            time += Self.frames
        }
        let ratio: Double = output / input
        return 10 * log10(ratio)
    }

    /// Calls the AU's own render block with `events` and returns how many allocations it made.
    func renderDirectly(_ events: UnsafePointer<AURenderEvent>) throws -> Int {
        let block = au.internalRenderBlock
        let pull: AURenderPullInputBlock = { _, _, _, _, _ in noErr }
        var stamp = AudioTimeStamp()
        stamp.mFlags = .sampleTimeValid
        var flags = AudioUnitRenderActionFlags()
        var status = noErr
        let count = try Allocations.count {
            status = block(&flags, &stamp, AUAudioFrameCount(Self.frames), 0, buffer.mutableAudioBufferList, events, pull)
        }
        try expect(status == noErr, "rendering failed with \(status)")
        return count
    }

    nonisolated static func sine(_ n: Int) -> Float {
        let phase: Double = Double(n % 48) / 48
        return Float(0.02 * sin(phase * 2 * Double.pi))
    }

    func value(_ a: ParamAddress) -> Double {
        Double(au.parameterTree!.parameter(withAddress: a.rawValue)!.value)
    }
}

/// Counts this thread's heap allocations with the hook that malloc's own tools use.
enum Allocations {
    typealias Logger = @convention(c) (UInt32, UInt, UInt, UInt, UInt, UInt32) -> Void
    static let seen = Atomic(0)
    nonisolated(unsafe) static var thread: pthread_t?

    static func count(_ body: () -> Void) throws -> Int {
        guard let hook = dlsym(UnsafeMutableRawPointer(bitPattern: -2), "malloc_logger")?
            .assumingMemoryBound(to: Logger?.self) else { throw Failure(text: "no malloc_logger") }
        thread = pthread_self()
        seen.store(0, ordering: .sequentiallyConsistent)
        hook.pointee = { type, _, _, _, _, _ in
            if type & 2 != 0, pthread_equal(pthread_self(), Allocations.thread) != 0 { Allocations.seen.add(1, ordering: .relaxed) }
        }
        body()
        hook.pointee = nil
        return seen.load(ordering: .sequentiallyConsistent)
    }
}

func profile(_ hl: Double, trim: Double = 0) -> HearingProfile {
    var p = HearingProfile.flat()
    p.left = Audiogram(points: Audiogram.standardFrequencies.map { AudiogramPoint(frequencyHz: $0, thresholdDBHL: hl) })
    p.right = p.left
    p.leftTrimDB[3] = trim
    return p
}

/// A session's state holding `p`, as versions before `sourceID` wrote it when `source` is nil.
@MainActor
func session(_ h: Host, _ p: HearingProfile, source: UUID? = nil) throws -> [String: Any] {
    var json = try JSONSerialization.jsonObject(
        with: PluginState(version: PluginState.currentVersion, profile: p).encoded()) as! [String: Any]
    json["sourceID"] = source?.uuidString
    var state = h.au.fullState ?? [:]
    state[PluginState.key] = try JSONSerialization.data(withJSONObject: json)
    return state
}

/// A host whose working copy is the saved profile "A", and that profile.
@MainActor
func hostWithA() throws -> (Host, SavedProfile) {
    var saved: SavedProfile!
    let h = try Host { store in
        saved = try store.saveNew(name: "A", profile: profile(20))
        store.saveWorkingCopy(WorkingCopy(profile: saved.profile, sourceID: saved.id))
    }
    try expect(h.au.sourceID == saved.id, "A is not the working copy's source")
    return (h, saved)
}

/// Schedules `value` for the output level and checks that it takes effect.
@MainActor
func scheduled(at time: AUEventSampleTime, ramp: AUAudioFrameCount = 0) throws {
    let h = try Host()
    let vm = PluginViewModel(audioUnit: h.au)
    try h.start()
    try h.render(10)
    h.au.scheduleParameterBlock(time, ramp, ParamAddress.outputGain.rawValue, -24)
    try h.render(3)
    Host.runMain()
    try expectNear(h.value(.outputGain), -24, 1e-6, "the parameter")
    Host.runMain(0.3)   // the parameter tree tells its observers in batches
    try expectNear(vm.outputGain, -24, 1e-6, "the editor's slider")
    try expectNear(try h.render(47), -24, 0.1, "the gain")
}

let tests: [(name: String, run: @MainActor () throws -> Void)] = [
    ("a_direct_write_sets_the_output_level", {
        let h = try Host()
        try h.start()
        try expectNear(try h.render(10), 0, 0.1, "the gain before")
        h.au.setParameter(.outputGain, -24)
        try expectNear(try h.render(50), -24, 0.1, "the gain")
        try expectNear(h.value(.outputGain), -24, 1e-6, "the parameter")
    }),

    // MARK: Which saved profile a session belongs to

    ("an_old_session_opened_before_the_editor_leaves_the_saved_profile_alone", {
        let (h, a) = try hostWithA()
        h.au.fullState = try session(h, profile(40, trim: 15))
        Host.runMain()
        let vm = PluginViewModel(audioUnit: h.au)
        try expect(vm.profile == profile(40, trim: 15), "the session's profile is not shown")
        try expect(!vm.save(), "Save did not ask for a name")
        try expect(h.store.saved(id: a.id)?.profile == a.profile, "A was overwritten")
    }),
    ("an_old_session_opened_after_the_editor_leaves_the_saved_profile_alone", {
        let (h, a) = try hostWithA()
        let vm = PluginViewModel(audioUnit: h.au)
        h.au.fullState = try session(h, profile(40, trim: 15))
        Host.runMain()
        try expect(vm.sourceID == nil && vm.currentName == nil, "the editor still shows A")
        try expect(!vm.save(), "Save did not ask for a name")
        try expect(h.store.saved(id: a.id)?.profile == a.profile, "A was overwritten")
    }),
    ("an_old_session_with_the_same_curve_still_loses_its_source", {
        let (h, a) = try hostWithA()
        let vm = PluginViewModel(audioUnit: h.au)
        h.au.fullState = try session(h, a.profile)
        Host.runMain()
        try expect(vm.sourceID == nil, "the editor still shows A")
    }),
    ("a_session_comes_back_with_its_own_source", {
        let (h, a) = try hostWithA()
        let b = try h.store.saveNew(name: "B", profile: profile(40))
        let vm = PluginViewModel(audioUnit: h.au)
        vm.load(b.id)
        let state = h.au.fullState
        vm.load(a.id)
        h.au.fullState = state
        Host.runMain()
        try expect(vm.currentName == "B", "the editor shows \(vm.currentName ?? "no name")")
        h.au.profile = profile(40, trim: 5)
        try expect(vm.save(), "Save asked for a name")
        try expect(h.store.saved(id: b.id)?.profile == profile(40, trim: 5), "B was not saved")
        try expect(h.store.saved(id: a.id)?.profile == a.profile, "A was overwritten")
    }),
    ("a_session_whose_source_is_gone_has_none", {
        let (h, a) = try hostWithA()
        h.au.fullState = try session(h, profile(40), source: UUID())
        Host.runMain()
        try expect(h.au.sourceID == nil, "the source is \(String(describing: h.au.sourceID))")
        try expect(h.au.profile == profile(40), "the session's profile is not loaded")
        _ = a
    }),
    ("an_empty_state_keeps_the_profile_and_its_source", {
        let (h, a) = try hostWithA()
        var state = h.au.fullState ?? [:]
        state[PluginState.key] = nil
        h.au.fullState = state
        Host.runMain()
        try expect(h.au.profile == a.profile && h.au.sourceID == a.id, "A is gone")
    }),
    ("the_working_copy_is_saved_with_the_restored_source", {
        let (h, _) = try hostWithA()
        h.au.fullState = try session(h, profile(40))
        Host.runMain(0.7)
        try expect(h.store.loadWorkingCopy() == WorkingCopy(profile: profile(40), sourceID: nil),
                   "the working copy is \(String(describing: h.store.loadWorkingCopy()?.sourceID))")
    }),

    // MARK: What a session contains

    ("a_session_holds_nothing_about_other_profiles_or_devices", {
        let (h, a) = try hostWithA()
        let b = try h.store.saveNew(name: "Private name", profile: profile(40))
        let device = OutputDevice(uid: "private-device-uid", name: "Private device")
        h.au.assign(device, profile: b.id)
        h.au.setActiveOutputs(ActiveOutputs(devices: [device]))
        for (kind, state) in [("fullState", h.au.fullState), ("fullStateForDocument", h.au.fullStateForDocument)] {
            let text = state!.map { key, value in
                key + ((value as? Data).map { String(decoding: $0, as: UTF8.self) } ?? "\(value)")
            }.joined(separator: "\n")
            try expect(text.contains(a.id.uuidString), "\(kind) does not say where its profile came from")
            for secret in ["Private name", b.id.uuidString, device.uid, device.name, "\"A\""] {
                try expect(!text.contains(secret), "\(kind) contains \(secret)")
            }
        }
    }),
    ("a_session_with_the_old_status_still_opens", {
        let (h, _) = try hostWithA()
        var state = try session(h, profile(40))
        state["audiocurve.status"] = Data("{\"profiles\":[]}".utf8)
        h.au.setParameter(.outputGain, -6)
        h.au.fullState = state
        Host.runMain()
        try expect(h.au.profile == profile(40), "the profile is not loaded")
        try expectNear(h.value(.outputGain), 0, 1e-6, "the output level")
    }),

    // MARK: Scheduled parameter changes

    ("an_immediate_event_sets_the_output_level", {
        try scheduled(at: AUEventSampleTime(AUEventSampleTimeImmediate))
    }),
    ("an_event_inside_a_block_sets_the_output_level", { try scheduled(at: 5_248) }),
    ("a_ramp_ends_at_its_target", { try scheduled(at: 5_248, ramp: 256) }),
    ("the_last_of_many_events_wins", {
        let h = try Host()
        try h.start()
        try h.render(1)
        for i in 0..<400 {
            h.au.scheduleParameterBlock(512 + Int64(i), 0, ParamAddress.outputGain.rawValue, AUValue(-Double(i % 40)))
            h.au.scheduleParameterBlock(512 + Int64(i), 0, ParamAddress.strength.rawValue, AUValue(i % 100))
        }
        try h.render(2)
        Host.runMain()
        try expectNear(h.value(.outputGain), -39, 1e-6, "the output level")
        try expectNear(h.value(.strength), 99, 1e-6, "the strength")
    }),
    ("an_event_for_an_unknown_parameter_is_ignored", {
        let h = try Host()
        try h.start()
        h.au.scheduleParameterBlock(AUEventSampleTime(AUEventSampleTimeImmediate), 0, 40, -24)
        try h.render(2)
        Host.runMain()
        try expectNear(try h.render(10), 0, 0.1, "the gain")
    }),
    ("an_audio_unit_that_could_not_be_created_does_not_crash", {
        _ = ParameterEventQueue()   // all that is left when `init` throws
    }),
    ("rendering_events_does_not_allocate", {
        // The hook works. (Through a pointer: the optimizer knows malloc itself, and would drop the
        // hook around a call to it.)
        typealias Malloc = @convention(c) (Int) -> UnsafeMutableRawPointer?
        let allocate = unsafeBitCast(dlsym(UnsafeMutableRawPointer(bitPattern: -2), "malloc"), to: Malloc.self)
        var kept: UnsafeMutableRawPointer?
        let one = try Allocations.count { kept = allocate(1000) }
        free(kept)
        try expect(one == 1, "the hook counted \(one) allocations, not 1")
        let h = try Host()
        try h.start()
        try h.render(1)
        var events = (0..<4).map { i in
            var e = AURenderEvent()
            e.parameter.eventType = .parameter
            e.parameter.parameterAddress = ParamAddress.outputGain.rawValue
            e.parameter.value = AUValue(-i)
            return e
        }
        let count = try events.withUnsafeMutableBufferPointer { list in
            for i in 0..<3 { list[i].head.next = list.baseAddress! + i + 1 }
            return try h.renderDirectly(list.baseAddress!)
        }
        try expect(count == 0, "\(count) allocations")
    }),

    // MARK: The gain chart

    ("the_gain_chart_shows_the_fixed_gain_when_compression_is_off", {
        let h = try Host { $0.saveWorkingCopy(WorkingCopy(profile: profile(60), sourceID: nil)) }
        let vm = PluginViewModel(audioUnit: h.au)
        let band = Bands.centers.firstIndex(of: 1000)!
        vm.set(.strength, 100)
        vm.setMode(.speech)
        try expectNear(vm.fitting(.left)[band].gainSoftDB, 36, 1e-9, "soft, with compression")
        try expectNear(vm.fitting(.left)[band].gainLoudDB, 15, 1e-9, "loud, with compression")
        vm.set(.compression, 0)
        for (mode, gain) in [(CompressionMode.speech, 15.0), (.music, 18), (.auto, 15 * 0.5 + 18 * 0.5)] {
            vm.setMode(mode)
            try expectNear(vm.fitting(.left)[band].gainSoftDB, gain, 1e-9, "soft, \(mode)")
            try expectNear(vm.fitting(.left)[band].gainLoudDB, gain, 1e-9, "loud, \(mode)")
            try expectNear(vm.mediumGain(.left)[band], gain, 1e-9, "medium, \(mode)")
        }
    }),
]

setvbuf(stdout, nil, _IOLBF, 0)   // a crash must not take the results so far with it
let filter = CommandLine.arguments.dropFirst().first ?? ""
var failed = 0
let chosen = tests.filter { filter.isEmpty || $0.name.contains(filter) }
for test in chosen {
    do {
        try test.run()
        print("test \(test.name) ... ok")
    } catch {
        failed += 1
        print("test \(test.name) ... FAILED\n  \((error as? Failure)?.text ?? "\(error)")")
    }
}
print("AU tests: \(chosen.count - failed) passed, \(failed) failed")
exit(failed == 0 && !chosen.isEmpty ? 0 : 1)
