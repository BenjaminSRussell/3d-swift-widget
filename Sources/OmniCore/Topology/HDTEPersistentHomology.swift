import Metal
import OmniRustCore
import simd

/// HDTEPersistentHomology: Calculates persistent homology on the GPU.
public final class HDTEPersistentHomology {
    
    private let context: MetalContext
    private let shaderLibrary: ShaderLibrary
    
    public init(context: MetalContext, shaderLibrary: ShaderLibrary) {
        self.context = context
        self.shaderLibrary = shaderLibrary
    }
    
    /// Computes a distance matrix for a set of points on the GPU.
    public func computeDistanceMatrix(pointsBuffer: MTLBuffer, count: Int) -> MTLBuffer? {
        guard let commandBuffer = context.makeCommandBuffer(),
              let pipeline = try? shaderLibrary.makeComputePipeline(functionName: "computeDistanceMatrix") else { return nil }
        
        // Output distance matrix: count * count floats
        let matrixSize = count * count * MemoryLayout<Float>.size
        let distanceMatrix = context.device.makeBuffer(length: matrixSize, options: .storageModePrivate)
        
        guard let encoder = commandBuffer.makeComputeCommandEncoder() else { return nil }
        encoder.setComputePipelineState(pipeline)
        encoder.setBuffer(pointsBuffer, offset: 0, index: 0)
        encoder.setBuffer(distanceMatrix, offset: 0, index: 1)
        
        var pointCount = UInt32(count)
        encoder.setBytes(&pointCount, length: MemoryLayout<UInt32>.size, index: 2)
        
        // Dispatch 2D grid
        let threadsPerThreadgroup = MTLSize(width: 16, height: 16, depth: 1)
        let threadgroupsPerGrid = MTLSize(
            width: (count + 15) / 16,
            height: (count + 15) / 16,
            depth: 1
        )
        
        encoder.dispatchThreadgroups(threadgroupsPerGrid, threadsPerThreadgroup: threadsPerThreadgroup)
        encoder.endEncoding()
        
        commandBuffer.commit()
        return distanceMatrix
    }

    /// Extracts edges (1-simplices) for the Rips Complex based on an epsilon threshold.
    /// Returns a buffer of int2 pairs representing edges.
    public func buildRipsComplex(distanceMatrix: MTLBuffer, count: Int, epsilon: Float) -> MTLBuffer? {
        guard let commandBuffer = context.makeCommandBuffer(),
              let pipeline = try? shaderLibrary.makeComputePipeline(functionName: "extractEdges") else { return nil }
        
        // Atomic counter for edge count
        let counterBuffer = context.device.makeBuffer(length: MemoryLayout<UInt32>.size, options: .storageModeShared)
        memset(counterBuffer?.contents(), 0, MemoryLayout<UInt32>.size)
        
        // Estimate max edges (worst case N^2/2) -- potentially huge, be careful.
        // For 1024 points -> ~500k edges. For 1M points -> Impossible.
        // We assume 'count' is a small subset (landmarks) e.g. < 4096.
        let maxEdges = min(count * count / 2, 2_000_000) 
        let edgeBuffer = context.device.makeBuffer(length: maxEdges * MemoryLayout<SIMD2<Int32>>.stride, options: .storageModePrivate)
        
        guard let encoder = commandBuffer.makeComputeCommandEncoder(), let edgeBuffer = edgeBuffer else { return nil }
        
        encoder.setComputePipelineState(pipeline)
        encoder.setBuffer(distanceMatrix, offset: 0, index: 0)
        encoder.setBuffer(edgeBuffer, offset: 0, index: 1)
        encoder.setBuffer(counterBuffer, offset: 0, index: 2)
        
        var consts = (UInt32(count), epsilon)
        encoder.setBytes(&consts, length: MemoryLayout<UInt32>.size + MemoryLayout<Float>.size, index: 3)
        
        let threadsPerThreadgroup = MTLSize(width: 16, height: 16, depth: 1)
        let threadgroupsPerGrid = MTLSize(
            width: (count + 15) / 16,
            height: (count + 15) / 16,
            depth: 1
        )
        
        encoder.dispatchThreadgroups(threadgroupsPerGrid, threadsPerThreadgroup: threadsPerThreadgroup)
        encoder.endEncoding()
        
        commandBuffer.commit()
        return edgeBuffer
    }

    /// Computes 0-dimensional persistent homology (connected components) using Union-Find.
    /// - Parameter edgeBuffer: Buffer containing int2 edges (indices).
    /// - Parameter distanceMatrix: Matrix containing edge weights.
    /// - Parameter count: Number of points.
    /// - Returns: A list of (birth, death) pairs for 0D features.
    /// Computes 0-dimensional persistent homology (connected components) using Union-Find.
    /// - Returns: A tuple containing the persistence pairs and the component assignment map (one ID per point).
    public func compute0DPersistence(edgeBuffer: MTLBuffer, edgeCount: Int, distanceMatrix: MTLBuffer, pointCount: Int) -> (pairs: [(Float, Float)], componentMap: [Int])? {
        // Read back data (Performance warning: synchronous CPU read)
        // In production, this should be double-buffered or async.
        let edges = edgeBuffer.contents().bindMemory(to: SIMD2<Int32>.self, capacity: edgeCount)
        let weights = distanceMatrix.contents().bindMemory(to: Float.self, capacity: pointCount * pointCount)
        
        // Union-find / filtration runs in the Rust core.
        let flatEdges = (0..<edgeCount).flatMap { [edges[$0].x, edges[$0].y] }
        let w = Array(UnsafeBufferPointer(start: weights, count: pointCount * pointCount))
        guard let r = persistence0d(edges: flatEdges, weights: w, pointCount: UInt64(pointCount)) else { return nil }
        let persistencePairs = stride(from: 0, to: r.pairs.count, by: 2).map { (r.pairs[$0], r.pairs[$0 + 1]) }
        let finalMap = r.componentMap.map { Int($0) }
        return (persistencePairs, finalMap)
    }
}
