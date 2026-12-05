import OmniRustCore
import simd

/// Maps 3D world coordinates to 2D screen space (and back), used to draw connector
/// lines from 3D data points to 2D side panels. The maths runs in the Rust core.
public struct ViewProjectionUnprojection {

    static func flat(_ m: simd_float4x4) -> [Float] {
        [m.columns.0, m.columns.1, m.columns.2, m.columns.3].flatMap { [$0.x, $0.y, $0.z, $0.w] }
    }

    /// Projects a 3D point to screen coordinates (origin top-left), or `nil` when it is
    /// outside the `0...1` NDC depth range or `w == 0`.
    public static func project(
        position: SIMD3<Float>,
        viewMatrix: simd_float4x4,
        projectionMatrix: simd_float4x4,
        viewportSize: SIMD2<Float>
    ) -> SIMD2<Float>? {
        guard let r = projectPoint(
            position: [position.x, position.y, position.z],
            view: flat(viewMatrix), projection: flat(projectionMatrix),
            viewport: [viewportSize.x, viewportSize.y]
        ) else { return nil }
        return SIMD2(r[0], r[1])
    }

    /// Unprojects a 2D screen point into a world-space ray.
    public static func unproject(
        screenPos: SIMD2<Float>,
        viewMatrix: simd_float4x4,
        projectionMatrix: simd_float4x4,
        viewportSize: SIMD2<Float>
    ) -> (origin: SIMD3<Float>, direction: SIMD3<Float>) {
        guard let r = unprojectPoint(
            screen: [screenPos.x, screenPos.y],
            view: flat(viewMatrix), projection: flat(projectionMatrix),
            viewport: [viewportSize.x, viewportSize.y]
        ) else { return (.zero, .zero) }
        return (SIMD3(r.origin[0], r.origin[1], r.origin[2]), SIMD3(r.direction[0], r.direction[1], r.direction[2]))
    }
}
