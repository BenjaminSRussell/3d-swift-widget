import Foundation
import OmniRustCore
import simd

/// OctreeNode: Spatial indexing for 10GB+ datasets
/// Expert Panel: Data Scientist - Handles infinite data without crashes
public struct OctreeNode {
    public var bounds: SIMD3<Float>
    public var size: Float
    public var children: [OctreeNode]?
    public var dataChunkID: UUID?  // Reference to disk-based data chunk
    public var isLoaded: Bool = false
    
    public init(bounds: SIMD3<Float>, size: Float) {
        self.bounds = bounds
        self.size = size
    }
    
    /// Checks if this node intersects the camera frustum (AABB test runs in the Rust core).
    public func intersects(frustum: Frustum) -> Bool {
        aabbIntersectsFrustum(bounds: [bounds.x, bounds.y, bounds.z], size: size,
                              planes: frustum.planes.flatMap { [$0.normal.x, $0.normal.y, $0.normal.z, $0.distance] })
    }

    /// Subdivides this node into 8 children (geometry from the Rust core).
    public mutating func subdivide() {
        let c = octreeSubdivide(bounds: [bounds.x, bounds.y, bounds.z], size: size)
        self.children = stride(from: 0, to: c.count, by: 4).map {
            OctreeNode(bounds: SIMD3(c[$0], c[$0 + 1], c[$0 + 2]), size: c[$0 + 3])
        }
    }
}

/// Frustum: Camera view frustum for culling
public struct Frustum {
    public struct Plane {
        public var normal: SIMD3<Float>
        public var distance: Float
        
        public init(normal: SIMD3<Float>, distance: Float) {
            self.normal = normal
            self.distance = distance
        }
    }
    
    public var planes: [Plane]
    
    public init(viewProjectionMatrix: simd_float4x4) {
        let m = viewProjectionMatrix
        let flat = [m.columns.0, m.columns.1, m.columns.2, m.columns.3].flatMap { [$0.x, $0.y, $0.z, $0.w] }
        let p = frustumPlanes(viewProjection: flat) ?? []
        planes = stride(from: 0, to: p.count, by: 4).map {
            Plane(normal: SIMD3(p[$0], p[$0 + 1], p[$0 + 2]), distance: p[$0 + 3])
        }
    }
}

/// StreamingOctree: Manages infinite data streaming
/// Expert Panel: Data Scientist - Only loads visible voxels
public actor StreamingOctree {
    private var root: OctreeNode
    private var loadedChunks: Set<UUID> = []
    private let maxLoadedChunks: Int
    
    public init(worldSize: Float, maxLoadedChunks: Int = 100) {
        self.root = OctreeNode(bounds: SIMD3<Float>(repeating: 0), size: worldSize)
        self.maxLoadedChunks = maxLoadedChunks
    }
    
    /// Loads visible chunks based on camera frustum
    /// - Parameter viewProjectionMatrix: Camera's view-projection matrix
    /// - Returns: Array of chunk IDs that are now visible
    public func loadVisibleChunks(viewProjectionMatrix: simd_float4x4) async -> [UUID] {
        let frustum = Frustum(viewProjectionMatrix: viewProjectionMatrix)
        var visibleChunks: [UUID] = []
        
        // Traverse octree and collect visible leaf nodes
        traverseAndLoad(node: root, frustum: frustum, visibleChunks: &visibleChunks)
        
        // Unload distant chunks if over limit (LRU)
        if loadedChunks.count > maxLoadedChunks {
            await unloadDistantChunks(keep: Set(visibleChunks))
        }
        
        return visibleChunks
    }
    
    private func traverseAndLoad(node: OctreeNode, frustum: Frustum, visibleChunks: inout [UUID]) {
        guard node.intersects(frustum: frustum) else {
            return
        }
        
        if let children = node.children {
            // Recurse into children
            for child in children {
                traverseAndLoad(node: child, frustum: frustum, visibleChunks: &visibleChunks)
            }
        } else {
            // Leaf node - load data chunk
            if let chunkID = node.dataChunkID {
                visibleChunks.append(chunkID)
                loadedChunks.insert(chunkID)
            }
        }
    }
    
    private func unloadDistantChunks(keep: Set<UUID>) async {
        let toUnload = loadedChunks.subtracting(keep)
        
        for chunkID in toUnload {
            // Unload chunk from memory
            await unloadChunk(chunkID)
            loadedChunks.remove(chunkID)
        }
        
        print("StreamingOctree: Unloaded \(toUnload.count) chunks, keeping \(loadedChunks.count)")
    }
    
    private func unloadChunk(_ chunkID: UUID) async {
        // TODO: Implement actual chunk unloading
        // This would release GPU buffers and memory
    }
    
    /// Loads a data chunk from disk
    private func loadChunk(_ chunkID: UUID) async throws -> Data {
        // TODO: Implement actual chunk loading from disk
        // This would read voxel data from a file
        return Data()
    }
}
