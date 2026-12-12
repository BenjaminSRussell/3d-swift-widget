import Metal
import OmniRustCore
import simd

/// GPU vertex layout for the debug grid (position + colour).
public struct Vertex {
    public var position: SIMD3<Float>
    public var color: SIMD4<Float>
}

public final class GridMeshGenerator {

    /// Generates a `size` x `size` line grid with `segments` cells per side.
    /// Geometry comes from the Rust core; this only uploads it to Metal buffers.
    /// Returns (vertexBuffer, indexBuffer, indexCount), or nil if the grid is too large
    /// for 16-bit indices or buffer creation fails.
    public static func generateGrid(device: MTLDevice, size: Float, segments: Int) -> (MTLBuffer?, MTLBuffer?, Int)? {
        guard segments > 0, let mesh = OmniRustCore.generateGrid(size: size, segments: UInt32(segments)) else { return nil }
        let count = mesh.positions.count / 3
        let vertices: [Vertex] = (0..<count).map { i in
            Vertex(position: SIMD3(mesh.positions[3 * i], mesh.positions[3 * i + 1], mesh.positions[3 * i + 2]),
                   color: SIMD4(mesh.colors[4 * i], mesh.colors[4 * i + 1], mesh.colors[4 * i + 2], mesh.colors[4 * i + 3]))
        }
        guard let vertexBuffer = device.makeBuffer(bytes: vertices, length: vertices.count * MemoryLayout<Vertex>.stride, options: .storageModeShared),
              let indexBuffer = device.makeBuffer(bytes: mesh.indices, length: mesh.indices.count * MemoryLayout<UInt16>.stride, options: .storageModeShared) else {
            return nil
        }
        return (vertexBuffer, indexBuffer, mesh.indices.count)
    }
}
