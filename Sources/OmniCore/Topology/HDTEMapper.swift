import Metal
import Foundation
import OmniRustCore

// MARK: - Mapper Data Structures

public struct MapperNode {
    public let id: Int
    public let members: [Int] // Indices of data points
    public let avgValue: Float
}

public struct MapperEdge {
    public let sourceId: Int
    public let targetId: Int
    public let weight: Float // Simplicial intersection size
}

public struct MapperGraph {
    public let nodes: [MapperNode]
    public let edges: [MapperEdge]
}

/// HDTEMapper: Implements the Mapper algorithm for topological data summarization.
public final class HDTEMapper {
    
    // Lens function configuration
    public enum Lens {
        case height(dim: Int)
        case eccentricity
        case density
    }
    
    public init() {}
    
    /// Computes the Mapper graph from high-dimensional data.
    /// - Parameters:
    ///   - data: Array of data points (pointers to memory or copied).
    ///   - lensValues: Computed lens function values for each point.
    ///   - intervals: Number of intervals in the cover.
    ///   - overlap: Percentage overlap (0.0 - 1.0).
    ///   - dbscanEpsilon: Clustering distance threshold.
    public func computeGraph(pointCount: Int, 
                           lensValues: [Float], 
                           intervals: Int, 
                           overlap: Float, 
                           clustering: (([Int]) -> [[Int]])) -> MapperGraph {
        
        // Cover, clustering orchestration and edge building run in the Rust core;
        // the clustering strategy itself is supplied by the caller.
        let g = withoutActuallyEscaping(clustering) { escaping in
            mapperGraph(pointCount: UInt64(pointCount), lensValues: lensValues, intervals: UInt32(intervals), overlap: overlap,
                        clusterer: ClosureClusterer(escaping))
        }
        let nodes = g.nodes.map { MapperNode(id: Int($0.id), members: $0.members.map { Int($0) }, avgValue: $0.avgValue) }
        let edges = g.edges.map { MapperEdge(sourceId: Int($0.sourceId), targetId: Int($0.targetId), weight: $0.weight) }
        return MapperGraph(nodes: nodes, edges: edges)
    }
}

private final class ClosureClusterer: Clusterer, @unchecked Sendable {
    let body: ([Int]) -> [[Int]]
    init(_ body: @escaping ([Int]) -> [[Int]]) { self.body = body }
    func cluster(indices: [UInt64]) -> [[UInt64]] {
        body(indices.map { Int($0) }).map { $0.map { UInt64($0) } }
    }
}
