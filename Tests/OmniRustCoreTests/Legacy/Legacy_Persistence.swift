import Foundation

/// Original union-find body of `HDTEPersistentHomology.compute0DPersistence`, on plain arrays.
enum LegacyPersistence {
    static func compute(edges: [(Int, Int)], weights: [Float], pointCount: Int) -> (pairs: [(Float, Float)], componentMap: [Int]) {
        var edgeList: [(u: Int, v: Int, weight: Float)] = []
        for (u, v) in edges { edgeList.append((u, v, weights[v * pointCount + u])) }
        edgeList.sort { $0.weight < $1.weight }
        var parent = Array(0..<pointCount)
        func find(_ i: Int) -> Int {
            if parent[i] == i { return i }
            parent[i] = find(parent[i])
            return parent[i]
        }
        func union(_ i: Int, _ j: Int) -> Bool {
            let rootI = find(i)
            let rootJ = find(j)
            if rootI != rootJ { parent[rootI] = rootJ; return true }
            return false
        }
        var persistencePairs: [(Float, Float)] = []
        for edge in edgeList {
            let rootU = find(edge.u)
            let rootV = find(edge.v)
            if rootU != rootV {
                persistencePairs.append((0.0, edge.weight))
                let _ = union(edge.u, edge.v)
            }
        }
        let remainingRoots = Set(parent.map { find($0) })
        for _ in remainingRoots { persistencePairs.append((0.0, Float.infinity)) }
        return (persistencePairs, (0..<pointCount).map { find($0) })
    }
}
