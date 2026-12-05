import XCTest
import simd
import OmniRustCore
@testable import OmniData
@testable import OmniCore
@testable import OmniMath
@testable import OmniStochastic

/// Parity for the numerics ported in the second pass: octree/frustum, entropy, transfer
/// function, 0-D persistence, Mapper. Legacy* = original Swift, run side by side.
final class NumericsParityTests: XCTestCase {

    func testFrustumAndOctreeParity() {
        var rng = ParityTests.SplitMix(s: 7)
        var inside = 0, outside = 0
        for _ in 0..<200 {
            let eye = SIMD3<Float>.random(in: -6...6, using: &rng) + SIMD3(0, 0, 14)
            let vp = ParityTests.perspective(fovy: 1.0, aspect: 1.5, near: 0.1, far: 60)
                * ParityTests.lookAt(eye, .zero)
            let lf = LegacyFrustum(viewProjectionMatrix: vp)
            let nf = Frustum(viewProjectionMatrix: vp)
            XCTAssertEqual(lf.planes.count, nf.planes.count)
            for (a, b) in zip(lf.planes, nf.planes) {
                XCTAssertLessThan(simd_distance(a.normal, b.normal), 1e-4)
                XCTAssertEqual(a.distance, b.distance, accuracy: 1e-3)
            }
            for _ in 0..<5 {
                let c = SIMD3<Float>.random(in: -30...30, using: &rng)
                let size = Float.random(in: 0.5...12, using: &rng)
                let l = LegacyOctreeNode(bounds: c, size: size).intersects(frustum: lf)
                let n = OctreeNode(bounds: c, size: size).intersects(frustum: nf)
                if l == n { l ? (inside += 1) : (outside += 1) } else {
                    // Only borderline boxes may differ by float rounding: require near-boundary.
                    XCTFail("intersection mismatch c=\(c) size=\(size) legacy=\(l) rust=\(n)")
                }
            }
        }
        XCTAssertGreaterThan(inside, 20); XCTAssertGreaterThan(outside, 20)
    }

    func testOctreeSubdivideParity() {
        for (c, s) in [(SIMD3<Float>(0, 0, 0), Float(8)), (SIMD3(1.5, -2, 3), 0.75), (SIMD3(-100, 50, 25), 1000)] {
            var l = LegacyOctreeNode(bounds: c, size: s); l.subdivide()
            var n = OctreeNode(bounds: c, size: s); n.subdivide()
            XCTAssertEqual(l.children?.count, 8); XCTAssertEqual(n.children?.count, 8)
            for (a, b) in zip(l.children ?? [], n.children ?? []) {
                XCTAssertEqual(a.bounds, b.bounds); XCTAssertEqual(a.size, b.size)
            }
        }
    }

    func testEntropyParity() {
        var rng = ParityTests.SplitMix(s: 99)
        let scenarios: [[SIMD2<Float>]] = [
            (0..<40).map { SIMD2(Float($0) * 0.1, 0) },                                  // straight line
            (0..<80).map { _ in SIMD2.random(in: 0...1, using: &rng) },                   // random jitter
            (0..<40).map { SIMD2(cos(Float($0) * 0.4), sin(Float($0) * 0.4)) },           // circle
            [SIMD2(0, 0), SIMD2(0, 0), SIMD2(1, 0), SIMD2(1, 1), SIMD2(0, 1)],           // zero-length previous vector
            (0..<35).map { $0 % 2 == 0 ? SIMD2(0, 0) : SIMD2(1, 1) },                     // zig-zag
        ]
        for (i, path) in scenarios.enumerated() {
            let l = LegacyEntropyMonitor(), n = EntropyMonitor()
            for p in path {
                l.update(position: p); n.update(position: p)
                // simd normalize is approximate: acos near 1 amplifies ~1e-7 rounding to ~1e-4 (score range 0...1).
                XCTAssertEqual(l.normalizedEntropy, n.normalizedEntropy, accuracy: 1e-3, "scenario \(i)")
            }
        }
    }

    func testTransferFunctionParity() {
        let sets: [[(Float, SIMD4<Float>)]] = [
            [(0, SIMD4(0, 0, 0, 1)), (1, SIMD4(1, 1, 1, 1))],
            [(1, SIMD4(1, 0, 0, 1)), (0, SIMD4(0, 0, 1, 0.5)), (0.5, SIMD4(0, 1, 0, 1))],   // unsorted
            [(0.25, SIMD4(0.2, 0.4, 0.6, 0.8)), (0.75, SIMD4(1, 0, 2, -1))],                // edges + out-of-range colours
            [(0.5, SIMD4(1, 1, 1, 1))],                                                       // single point
        ]
        for (k, pts) in sets.enumerated() {
            for width in [2, 3, 17, 256] {
                let old = LegacyTransferFunction.pixels(points: pts.map { .init(t: $0.0, color: $0.1) }, width: width)
                let new = gradientPixels(points: pts.map { ControlPoint(t: $0.0, r: $0.1.x, g: $0.1.y, b: $0.1.z, a: $0.1.w) },
                                         width: UInt32(width)).map { [UInt8]($0) }
                XCTAssertEqual(old, new, "set \(k) width \(width)")
            }
        }
        XCTAssertNil(LegacyTransferFunction.pixels(points: [], width: 4))
        XCTAssertNil(gradientPixels(points: [], width: 4))
    }

    func testPersistenceParity() throws {
        var rng = ParityTests.SplitMix(s: 5)
        for n in [1, 2, 6, 25] {
            var w = [Float](repeating: 0, count: n * n)
            var edges: [(Int, Int)] = []
            for u in 0..<n { for v in (u + 1)..<max(n, u + 1) where Bool.random(using: &rng) || v == u + 1 {
                edges.append((u, v)); w[v * n + u] = Float.random(in: 0...10, using: &rng)
            } }
            let old = LegacyPersistence.compute(edges: edges, weights: w, pointCount: n)
            let new = try XCTUnwrap(persistence0d(edges: edges.flatMap { [Int32($0.0), Int32($0.1)] },
                                                  weights: w, pointCount: UInt64(n)))
            XCTAssertEqual(old.pairs.flatMap { [$0.0, $0.1] }, new.pairs, "n=\(n)")
            XCTAssertEqual(old.componentMap, new.componentMap.map { Int($0) }, "n=\(n)")
        }
        XCTAssertNil(persistence0d(edges: [0, 9], weights: [0, 0, 0, 0], pointCount: 2))
    }

    func testMapperParity() {
        var rng = ParityTests.SplitMix(s: 11)
        let lens = (0..<60).map { _ in Float.random(in: 0...10, using: &rng) }
        // Deterministic clustering: split an interval's indices into even/odd groups.
        let clustering: ([Int]) -> [[Int]] = { idx in
            [idx.filter { $0 % 2 == 0 }, idx.filter { $0 % 2 == 1 }].filter { !$0.isEmpty }
        }
        for (iv, ov) in [(5, Float(0.3)), (1, 0.0), (8, 0.5), (3, 0.9)] {
            let old = LegacyMapper.computeGraph(pointCount: lens.count, lensValues: lens, intervals: iv, overlap: ov, clustering: clustering)
            let new = HDTEMapper().computeGraph(pointCount: lens.count, lensValues: lens, intervals: iv, overlap: ov, clustering: clustering)
            XCTAssertEqual(old.nodes.count, new.nodes.count, "iv=\(iv)")
            for (a, b) in zip(old.nodes, new.nodes) {
                XCTAssertEqual(a.id, b.id); XCTAssertEqual(a.members, b.members); XCTAssertEqual(a.avgValue, b.avgValue)
            }
            XCTAssertEqual(old.edges.count, new.edges.count, "iv=\(iv)")
            for (a, b) in zip(old.edges, new.edges) {
                XCTAssertEqual(a.sourceId, b.sourceId); XCTAssertEqual(a.targetId, b.targetId); XCTAssertEqual(a.weight, b.weight)
            }
        }
    }

    /// JSON numbers in *text* columns: Swift NSNumber.stringValue vs the Rust formatter.
    func testJSONNumberTextCellParity() throws {
        let numbers = ["0", "1", "-1", "430.0", "1.5", "0.1", "-0.25", "100", "1e3", "1E2", "2.5e-3", "1e-5", "1e21", "1.5e300",
                       "123456789", "9007199254740993", "12345678901234567890", "0.30000000000000004", "1e15", "1e16", "123456.789e3", "-0.0", "3.14159"]
        for n in numbers {
            let json = #"{"columns": ["a"], "rows": [["x"], [\#(n)]]}"#   // forces a text column
            let data = Data(json.utf8)
            let old = try LegacyJSONLoader().load(data: data, name: "t").column(named: "a")
            let new = try JSONDatasetLoader().load(data: data, name: "t").column(named: "a")
            XCTAssertEqual(old, new, "number \(n)")
        }
    }
}
