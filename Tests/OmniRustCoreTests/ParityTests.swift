import XCTest
import simd
import OmniRustCore
@testable import OmniData
@testable import OmniCore

/// Parity: the original pure-Swift logic (kept verbatim in `Legacy/`) vs the Rust core
/// reached through the shipping Swift wrappers. Same inputs must give same outputs.
final class ParityTests: XCTestCase {
    static let root = URL(fileURLWithPath: #filePath)
        .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()

    // MARK: helpers

    /// Equality that treats NaN == NaN (bit-compares floats).
    func same(_ a: DatasetColumn?, _ b: DatasetColumn?, file: StaticString = #filePath, line: UInt = #line) -> Bool {
        switch (a, b) {
        case (.numeric(let x)?, .numeric(let y)?): return x.map(\.bitPattern) == y.map(\.bitPattern)
        case (.text(let x)?, .text(let y)?): return x == y
        default: return false
        }
    }

    func assertSame(_ old: () throws -> TabularDataset, _ new: () throws -> TabularDataset,
                    _ label: String, file: StaticString = #filePath, line: UInt = #line) {
        let o = Result { try old() }, n = Result { try new() }
        switch (o, n) {
        case (.success(let a), .success(let b)):
            XCTAssertEqual(a.name, b.name, label, file: file, line: line)
            XCTAssertEqual(a.columnNames, b.columnNames, label, file: file, line: line)
            XCTAssertEqual(a.rowCount, b.rowCount, label, file: file, line: line)
            for c in a.columnNames {
                XCTAssertTrue(same(a.column(named: c), b.column(named: c)), "\(label): column \(c)", file: file, line: line)
            }
        case (.failure(let a), .failure(let b)):
            if let a = a as? DatasetError, let b = b as? DatasetError {
                XCTAssertEqual(a, b, label, file: file, line: line)
            } // non-DatasetError (Foundation JSON errors) vs .invalidJSON: both failing is the parity.
        default:
            XCTFail("\(label): legacy=\(o) rust=\(n)", file: file, line: line)
        }
    }

    // MARK: CSV

    static let csvCorpus: [(String, String)] = [
        ("basic", "a,b\n1,2\n3,4\n"),
        ("no trailing newline", "a,b\n1,2"),
        ("crlf", "a,b\r\n1,2\r\n3,4\r\n"),
        ("bare cr", "a,b\r1,2\r3,4\r"),
        ("bom", "\u{FEFF}a,b\n1,2\n"),
        ("quoted comma/quote", "n,v\n\"x, y\",1\n\"say \"\"hi\"\"\",2\n"),
        ("multiline field", "a,b\n1,\"l1\nl2\"\n2,x\n"),
        ("multiline crlf field", "a,b\r\n1,\"l1\r\nl2\"\r\n"),
        ("blank lines", "a,b\n\n1,2\n\n\n3,4\n\n"),
        ("empty cells -> NaN", "a,b\n1,\n,2\n3,4\n"),
        ("all-empty column is text", "a,b\n1,\n2,\n"),
        ("whitespace trims", " a , b \n 1 , 2 \n"),
        ("mixed column is text", "a\n1\nx\n3\n"),
        ("exponent/sign", "a\n1e3\n-2.5E-2\n+4\n.5\n"),
        ("nan/inf tokens", "a\nnan\ninf\n-inf\n1\n"),
        ("header only", "a,b\n"),
        ("header only no newline", "a,b"),
        ("ragged short", "a,b\n1\n"),
        ("ragged long", "a,b\n1,2,3\n"),
        ("duplicate header", "a,a\n1,2\n"),
        ("unterminated quote", "a\n\"oops\n"),
        ("unterminated quote later", "a,b\n1,2\n3,\"x\n4,5\n"),
        ("empty input", ""),
        ("only newlines", "\n\n"),
        ("quote mid-field is literal", "a\nab\"c\n"),
        ("unicode", "名前,値\nα,1\nβ,2\n"),
        ("leading zeros", "a\n007\n010\n"),
    ]

    func testCSVParityCorpus() {
        for (label, text) in Self.csvCorpus {
            let data = Data(text.utf8)
            assertSame({ try LegacyCSVLoader().load(data: data, name: "t") },
                       { try CSVDatasetLoader().load(data: data, name: "t") }, "csv:\(label)")
        }
    }

    func testTSVParity() {
        let data = Data("a\tb\n1\t\"x\ty\"\n2\tz\n".utf8)
        assertSame({ try LegacyCSVLoader(delimiter: "\t").load(data: data, name: "t") },
                   { try CSVDatasetLoader(delimiter: "\t").load(data: data, name: "t") }, "tsv")
    }

    func testFixtureFilesParity() throws {
        let dir = Self.root.appendingPathComponent("Tests/OmniDataTests/Fixtures")
        for f in ["elevation_sample.csv", "elevation_sample.json"] {
            let url = dir.appendingPathComponent(f)
            let data = try Data(contentsOf: url)
            let name = url.deletingPathExtension().lastPathComponent
            assertSame({ url.pathExtension == "csv" ? try LegacyCSVLoader().load(data: data, name: name)
                                                    : try LegacyJSONLoader().load(data: data, name: name) },
                       { try DatasetLoading.load(contentsOf: url) }, f)
        }
    }

    // MARK: JSON

    static let jsonCorpus: [(String, String)] = [
        ("objects", #"[{"x": 1, "y": 2.5, "tag": "a", "ok": true}, {"x": 3, "y": -1, "tag": "b", "ok": false}]"#),
        ("missing keys", #"[{"a": 1}, {"b": 2}, {"a": 3, "b": 4}]"#),
        ("nulls", #"[{"a": null, "b": 1}, {"a": 2, "b": null}]"#),
        ("table", #"{"columns": ["a", "b"], "rows": [[1, "x"], [2, "y"]]}"#),
        ("table integral floats in text col", #"{"columns": ["a"], "rows": [[430.0], ["x"], [1.5]]}"#),
        ("table bool", #"{"columns": ["a"], "rows": [[true], [false]]}"#),
        ("table ragged", #"{"columns": ["a", "b"], "rows": [[1, 2], [3]]}"#),
        ("table empty columns", #"{"columns": [], "rows": []}"#),
        ("table missing rows", #"{"columns": ["a"]}"#),
        ("empty array", "[]"),
        ("array of empty objects", "[{}, {}]"),
        ("scalar", "5"),
        ("array of scalars", "[1, 2]"),
        ("invalid", "{"),
    ]

    func testJSONParityCorpus() {
        for (label, text) in Self.jsonCorpus {
            let data = Data(text.utf8)
            assertSame({ try LegacyJSONLoader().load(data: data, name: "t") },
                       { try JSONDatasetLoader().load(data: data, name: "t") }, "json:\(label)")
        }
    }

    // MARK: vertex mapping

    func testVertexMappingParity() throws {
        let csv = "x,y,z,v,s\n1,10,100,0.5,a\n2,20,200,,b\n3,30,300,1.5,c\n4,40,400,2.5,d\n5,5,5,3,e\n7,7,7,7,f\n"
        let ds = try LegacyCSVLoader().load(data: Data(csv.utf8), name: "m")
        let constant = try LegacyCSVLoader().load(data: Data("x,y\n2,2\n2,2\n".utf8), name: "c")
        let sample = try LegacyCSVLoader().load(
            data: Data(contentsOf: Self.root.appendingPathComponent("Sources/OmniversalApp/Resources/sample_terrain.csv")), name: "terrain")
        let cases: [(TabularDataset, [(String, String, String?, String?, Bool)])] = [
            (ds, [("x", "y", nil, nil, true), ("x", "y", "z", nil, true), ("x", "y", "z", "v", true),
                  ("x", "y", "z", "v", false), ("x", "y", nil, "v", true), ("s", "y", nil, nil, true),
                  ("nope", "y", nil, nil, true), ("x", "y", "z", "s", true), ("x", "y", "missing", nil, true)]),
            (constant, [("x", "y", nil, nil, true), ("x", "y", nil, nil, false)]),
            (sample, [("x_km", "y_km", "elevation_m", "rainfall_mm", true)]),
        ]
        for (data, mappings) in cases {
            for (x, y, z, v, n) in mappings {
                let old = Result { try LegacyVertexMapping(x: x, y: y, z: z, value: v, normalize: n).vertices(from: data) }
                let new = Result { try VertexMapping(x: x, y: y, z: z, value: v, normalize: n).vertices(from: data) }
                let label = "\(data.name):\(x),\(y),\(z ?? "-"),\(v ?? "-"),\(n)"
                switch (old, new) {
                case (.success(let a), .success(let b)):
                    XCTAssertEqual(a.count, b.count, label)
                    for (p, q) in zip(a, b) {
                        XCTAssertEqual(p.x, q.x, accuracy: 1e-6, label); XCTAssertEqual(p.y, q.y, accuracy: 1e-6, label)
                        XCTAssertEqual(p.z, q.z, accuracy: 1e-6, label); XCTAssertEqual(p.w, q.w, accuracy: 1e-6, label)
                    }
                case (.failure(let a as DatasetError), .failure(let b as DatasetError)): XCTAssertEqual(a, b, label)
                default: XCTFail("\(label): legacy=\(old) rust=\(new)")
                }
            }
        }
    }

    // MARK: projection

    struct SplitMix: RandomNumberGenerator {
        var s: UInt64
        mutating func next() -> UInt64 {
            s &+= 0x9E37_79B9_7F4A_7C15
            var z = s
            z = (z ^ (z >> 30)) &* 0xBF58_476D_1CE4_E5B9
            z = (z ^ (z >> 27)) &* 0x94D0_49BB_1331_11EB
            return z ^ (z >> 31)
        }
    }

    /// Right-handed look-at and 0...1-depth perspective (Metal conventions).
    static func lookAt(_ eye: SIMD3<Float>, _ target: SIMD3<Float>) -> simd_float4x4 {
        let f = simd_normalize(target - eye)
        let s = simd_normalize(simd_cross(f, SIMD3(0, 1, 0)))
        let u = simd_cross(s, f)
        return simd_float4x4(columns: (
            SIMD4(s.x, u.x, -f.x, 0), SIMD4(s.y, u.y, -f.y, 0), SIMD4(s.z, u.z, -f.z, 0),
            SIMD4(-simd_dot(s, eye), -simd_dot(u, eye), simd_dot(f, eye), 1)))
    }

    static func perspective(fovy: Float, aspect: Float, near: Float, far: Float) -> simd_float4x4 {
        let ys = 1 / tan(fovy * 0.5), xs = ys / aspect, zs = far / (near - far)
        return simd_float4x4(columns: (SIMD4(xs, 0, 0, 0), SIMD4(0, ys, 0, 0), SIMD4(0, 0, zs, -1), SIMD4(0, 0, zs * near, 0)))
    }

    func testProjectionUnprojectionParity() {
        var rng = SplitMix(s: 42)
        let viewport = SIMD2<Float>(800, 600)
        var projected = 0
        for _ in 0..<500 {
            let eye = SIMD3<Float>.random(in: -8...8, using: &rng) + SIMD3(0, 0, 12)
            let view = Self.lookAt(eye, SIMD3(0, 0, 0))
            let proj = Self.perspective(fovy: Float.random(in: 0.5...1.6, using: &rng), aspect: 4.0 / 3.0, near: 0.1, far: 100)
            let p = SIMD3<Float>.random(in: -6...6, using: &rng)
            let a = LegacyProjection.project(position: p, viewMatrix: view, projectionMatrix: proj, viewportSize: viewport)
            let b = ViewProjectionUnprojection.project(position: p, viewMatrix: view, projectionMatrix: proj, viewportSize: viewport)
            XCTAssertEqual(a == nil, b == nil, "visibility mismatch for \(p)")
            if let a, let b {
                projected += 1
                XCTAssertEqual(a.x, b.x, accuracy: 0.05); XCTAssertEqual(a.y, b.y, accuracy: 0.05)
            }
            let s = SIMD2<Float>.random(in: 0...1, using: &rng) * viewport
            let ra = LegacyProjection.unproject(screenPos: s, viewMatrix: view, projectionMatrix: proj, viewportSize: viewport)
            let rb = ViewProjectionUnprojection.unproject(screenPos: s, viewMatrix: view, projectionMatrix: proj, viewportSize: viewport)
            XCTAssertLessThan(simd_distance(ra.origin, rb.origin), 0.05)
            XCTAssertLessThan(simd_distance(ra.direction, rb.direction), 1e-3)
        }
        XCTAssertGreaterThan(projected, 100, "corpus should exercise the visible path")
    }

    // MARK: grid

    func testGridParity() throws {
        for (size, segs) in [(20.0 as Float, 40), (1.0, 1), (7.5, 3), (100, 255)] {
            let old = LegacyGrid.generate(size: size, segments: segs)
            let new = try XCTUnwrap(OmniRustCore.generateGrid(size: size, segments: UInt32(segs)))
            XCTAssertEqual(new.indices, old.indices, "indices \(size)/\(segs)")
            XCTAssertEqual(new.positions.count, old.positions.count * 3)
            for (i, p) in old.positions.enumerated() {
                XCTAssertEqual(new.positions[3 * i], p.x); XCTAssertEqual(new.positions[3 * i + 1], p.y)
                XCTAssertEqual(new.positions[3 * i + 2], p.z)
            }
            XCTAssertEqual(Array(new.colors.prefix(4)), [0, 1, 1, 1])
        }
        XCTAssertNil(OmniRustCore.generateGrid(size: 1, segments: 256), "legacy would trap on UInt16 overflow")
    }
}
