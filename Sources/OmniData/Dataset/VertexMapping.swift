import Foundation
import OmniRustCore

/// Describes how dataset columns become per-vertex attributes.
///
/// Each emitted vertex is a `SIMD4<Float>`: `xyz` = position, `w` = scalar value
/// (fed through a transfer function for colour). Positions are normalised into
/// `[-1, 1]` and the value into `[0, 1]` unless `normalize` is false.
/// The mapping itself runs in the Rust core.
public struct VertexMapping: Equatable, Sendable {
    public var x: String
    public var y: String
    public var z: String?
    public var value: String?
    public var normalize: Bool

    public init(x: String, y: String, z: String? = nil, value: String? = nil, normalize: Bool = true) {
        self.x = x; self.y = y; self.z = z; self.value = value; self.normalize = normalize
    }

    /// Rows where any mapped column is NaN are dropped.
    public func vertices(from dataset: some Dataset) throws -> [SIMD4<Float>] {
        var names: [String] = []
        var cols: [CoreColumn] = []
        for n in dataset.columnNames {
            switch dataset.column(named: n) {
            case .numeric(let v)?: names.append(n); cols.append(.numeric(values: v))
            case .text(let v)?: names.append(n); cols.append(.text(values: v))
            case nil: break
            }
        }
        let table = CoreTable(name: dataset.name, columnNames: names, columns: cols, rowCount: UInt64(dataset.rowCount))
        let out = try withCore { try mapVertices(table: table, x: x, y: y, z: z, value: value, normalize: normalize) }
        return out.map { SIMD4($0.x, $0.y, $0.z, $0.w) }
    }
}
