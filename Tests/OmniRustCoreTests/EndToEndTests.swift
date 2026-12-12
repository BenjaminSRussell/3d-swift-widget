import XCTest
import Metal
import OmniRustCore
@testable import OmniData
@testable import OmniCore

/// Runs the shipping app's real data path through the Rust core: the OmniversalApp's own
/// sample dataset and mapping, then projection and grid upload.
final class EndToEndTests: XCTestCase {
    func testAppSampleDatasetLoadsMapsAndProjects() throws {
        let url = ParityTests.root.appendingPathComponent("Sources/OmniversalApp/Resources/sample_terrain.csv")
        let ds = try DatasetLoading.load(contentsOf: url)
        XCTAssertEqual(ds.columnNames, ["x_km", "y_km", "elevation_m", "rainfall_mm"])
        XCTAssertGreaterThan(ds.rowCount, 100)
        // Same mapping OmniversalApp uses (App.swift).
        let verts = try VertexMapping(x: "x_km", y: "y_km", z: "elevation_m", value: "rainfall_mm").vertices(from: ds)
        XCTAssertEqual(verts.count, ds.rowCount)
        for v in verts {
            XCTAssertTrue((-1...1).contains(v.x) && (-1...1).contains(v.y) && (-1...1).contains(v.z) && (0...1).contains(v.w))
        }
        let view = ParityTests.lookAt(SIMD3(0, 0, 4), .zero)
        let proj = ParityTests.perspective(fovy: 1, aspect: 1, near: 0.1, far: 50)
        let hits = verts.compactMap {
            ViewProjectionUnprojection.project(position: SIMD3($0.x, $0.y, $0.z), viewMatrix: view,
                                               projectionMatrix: proj, viewportSize: SIMD2(512, 512))
        }
        XCTAssertEqual(hits.count, verts.count, "all normalised points are in front of the camera")
    }

    func testGridUploadsToMetalBuffers() throws {
        guard let device = MTLCreateSystemDefaultDevice() else { throw XCTSkip("No Metal device (virtualised runner)") }
        let (vb, ib, count) = try XCTUnwrap(GridMeshGenerator.generateGrid(device: device, size: 20, segments: 40))
        XCTAssertEqual(count, 2 * 2 * 40 * 41)
        XCTAssertEqual(vb?.length, 41 * 41 * MemoryLayout<Vertex>.stride)
        XCTAssertEqual(ib?.length, count * 2)
    }

    func testErrorsSurfaceAsSwiftDatasetError() {
        XCTAssertThrowsError(try CSVDatasetLoader().load(data: Data("a,b\n1\n".utf8), name: "t")) {
            XCTAssertEqual($0 as? DatasetError, .rowWidth(row: 2, expected: 2, found: 1))
        }
    }
}
