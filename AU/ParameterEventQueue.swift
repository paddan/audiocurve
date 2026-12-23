import AudioToolbox
import Synchronization

/// Carries the parameter changes a host schedules from the audio thread to the main queue, where
/// they are written like any other change. It keeps the latest value per parameter, so it cannot
/// fill up. A ramp counts as its target. The timing is not sample accurate: the kernel's settings
/// have a single writer, the main queue.
final class ParameterEventQueue: @unchecked Sendable {
    private static let count = ParamAddress.allCases.count

    /// The latest value (its bits) of each parameter whose bit is set in `pending`.
    private let values: UnsafeMutablePointer<Atomic<UInt32>>
    private let pending = Atomic<UInt32>(0)
    /// Wakes the main queue. Merging data into the source neither allocates nor blocks.
    private let wake = DispatchSource.makeUserDataOrSource(queue: .main)
    /// Called on the main queue for every parameter that changed. Set it before rendering starts.
    var onChange: ((ParamAddress, AUValue) -> Void)?

    init() {
        values = .allocate(capacity: Self.count)
        for i in 0..<Self.count { (values + i).initialize(to: Atomic(0)) }
        wake.setEventHandler { [weak self] in self?.drain() }
        wake.activate()   // at once: releasing a source that never was active crashes
    }

    deinit {
        wake.cancel()
        values.deinitialize(count: Self.count)
        values.deallocate()
    }

    private func drain() {
        let changed = pending.exchange(0, ordering: .acquiring)
        for a in ParamAddress.allCases where changed & (1 << UInt32(a.rawValue)) != 0 {
            onChange?(a, AUValue(bitPattern: values[Int(a.rawValue)].load(ordering: .relaxed)))
        }
    }

    /// Takes the parameter changes from a render block's event list. Audio thread: no locks, no allocation.
    func push(_ first: UnsafePointer<AURenderEvent>?) {
        var changed: UInt32 = 0
        var next = first
        while let event = next {
            let type = event.pointee.head.eventType
            if type == .parameter || type == .parameterRamp {
                let e = event.pointee.parameter
                if e.parameterAddress < AUParameterAddress(Self.count) {
                    values[Int(e.parameterAddress)].store(e.value.bitPattern, ordering: .relaxed)
                    changed |= 1 << UInt32(e.parameterAddress)
                }
            }
            next = event.pointee.head.next.map { UnsafePointer($0) }
        }
        guard changed != 0 else { return }
        // Before the wake-up, so that it always finds these bits.
        pending.bitwiseOr(changed, ordering: .sequentiallyConsistent)
        wake.or(data: 1)
    }
}
