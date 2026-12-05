import Foundation
import OmniRustCore
import simd

/// Phase 27.1: Neural Focus Tracking
/// Analyzes mouse/touch movement entropy to determine "User Focus". The maths runs in the Rust core.
public final class EntropyMonitor {
    private let core = CoreEntropyMonitor()

    public var normalizedEntropy: Float { core.normalizedEntropy() }

    public init() {}

    /// Updates with new cursor/touch position
    public func update(position: SIMD2<Float>) {
        core.update(x: position.x, y: position.y)
    }
}
