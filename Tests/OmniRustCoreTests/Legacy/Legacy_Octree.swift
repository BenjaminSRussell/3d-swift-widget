import Foundation
import simd

/// LegacyOctreeNode: Spatial indexing for 10GB+ datasets
/// Expert Panel: Data Scientist - Handles infinite data without crashes
struct LegacyOctreeNode {
    var bounds: SIMD3<Float>
    var size: Float
    var children: [LegacyOctreeNode]?
    var dataChunkID: UUID?  // Reference to disk-based data chunk
    var isLoaded: Bool = false
    
    init(bounds: SIMD3<Float>, size: Float) {
        self.bounds = bounds
        self.size = size
    }
    
    /// Checks if this node intersects the camera frustum
    func intersects(frustum: LegacyFrustum) -> Bool {
        // AABB vs LegacyFrustum intersection test
        let min = bounds - SIMD3<Float>(repeating: size / 2)
        let max = bounds + SIMD3<Float>(repeating: size / 2)
        
        for plane in frustum.planes {
            let pVertex = SIMD3<Float>(
                plane.normal.x > 0 ? max.x : min.x,
                plane.normal.y > 0 ? max.y : min.y,
                plane.normal.z > 0 ? max.z : min.z
            )
            
            if dot(plane.normal, pVertex) + plane.distance < 0 {
                return false
            }
        }
        
        return true
    }
    
    /// Subdivides this node into 8 children
    mutating func subdivide() {
        let halfSize = size / 2
        let quarterSize = size / 4
        
        var newChildren: [LegacyOctreeNode] = []
        
        for x in 0..<2 {
            for y in 0..<2 {
                for z in 0..<2 {
                    let offset = SIMD3<Float>(
                        Float(x) * halfSize - quarterSize,
                        Float(y) * halfSize - quarterSize,
                        Float(z) * halfSize - quarterSize
                    )
                    
                    let childBounds = bounds + offset
                    newChildren.append(LegacyOctreeNode(bounds: childBounds, size: halfSize))
                }
            }
        }
        
        self.children = newChildren
    }
}

/// LegacyFrustum: Camera view frustum for culling
struct LegacyFrustum {
    struct Plane {
        var normal: SIMD3<Float>
        var distance: Float
        
        init(normal: SIMD3<Float>, distance: Float) {
            self.normal = normal
            self.distance = distance
        }
    }
    
    var planes: [Plane]
    
    init(viewProjectionMatrix: simd_float4x4) {
        // Extract frustum planes from view-projection matrix
        // Left, Right, Bottom, Top, Near, Far
        planes = []
        
        let m = viewProjectionMatrix
        
        // Left plane
        planes.append(Plane(
            normal: normalize(SIMD3(m[0][3] + m[0][0], m[1][3] + m[1][0], m[2][3] + m[2][0])),
            distance: m[3][3] + m[3][0]
        ))
        
        // Right plane
        planes.append(Plane(
            normal: normalize(SIMD3(m[0][3] - m[0][0], m[1][3] - m[1][0], m[2][3] - m[2][0])),
            distance: m[3][3] - m[3][0]
        ))
        
        // Bottom plane
        planes.append(Plane(
            normal: normalize(SIMD3(m[0][3] + m[0][1], m[1][3] + m[1][1], m[2][3] + m[2][1])),
            distance: m[3][3] + m[3][1]
        ))
        
        // Top plane
        planes.append(Plane(
            normal: normalize(SIMD3(m[0][3] - m[0][1], m[1][3] - m[1][1], m[2][3] - m[2][1])),
            distance: m[3][3] - m[3][1]
        ))
        
        // Near plane
        planes.append(Plane(
            normal: normalize(SIMD3(m[0][2], m[1][2], m[2][2])),
            distance: m[3][2]
        ))
        
        // Far plane
        planes.append(Plane(
            normal: normalize(SIMD3(m[0][3] - m[0][2], m[1][3] - m[1][2], m[2][3] - m[2][2])),
            distance: m[3][3] - m[3][2]
        ))
    }
}


