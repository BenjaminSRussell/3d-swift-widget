import Foundation
import OmniRustCore

/// A column of tabular data. Numeric columns are stored as `Float` so they can be
/// uploaded to the GPU without conversion; anything else is kept as text.
public enum DatasetColumn: Equatable, Sendable {
    case numeric([Float])
    case text([String])

    public var count: Int {
        switch self {
        case .numeric(let v): return v.count
        case .text(let v): return v.count
        }
    }

    public var floats: [Float]? {
        if case .numeric(let v) = self { return v }
        return nil
    }
}

/// Anything that can present itself as named, equal-length columns.
public protocol Dataset: Sendable {
    var name: String { get }
    var columnNames: [String] { get }
    var rowCount: Int { get }
    func column(named: String) -> DatasetColumn?
}

public extension Dataset {
    /// Float values for a numeric column, or `nil` if the column is missing or textual.
    func floats(_ name: String) -> [Float]? { column(named: name)?.floats }

    /// Inclusive min/max of a numeric column.
    func range(of name: String) -> ClosedRange<Float>? {
        guard let v = floats(name), let lo = v.min(), let hi = v.max() else { return nil }
        return lo...hi
    }
}

/// In-memory column store produced by the loaders.
public struct TabularDataset: Dataset, Equatable {
    public let name: String
    public let columnNames: [String]
    public let columns: [String: DatasetColumn]
    public let rowCount: Int

    public init(name: String, columnNames: [String], columns: [String: DatasetColumn]) throws {
        let counts = Set(columnNames.compactMap { columns[$0]?.count })
        guard counts.count <= 1, columnNames.allSatisfy({ columns[$0] != nil }) else {
            throw DatasetError.raggedColumns
        }
        self.name = name
        self.columnNames = columnNames
        self.columns = columns
        self.rowCount = counts.first ?? 0
    }

    public func column(named: String) -> DatasetColumn? { columns[named] }

    /// Builds the store from the Rust core's table (all parsing/typing happens in Rust).
    init(core t: CoreTable) throws {
        var columns: [String: DatasetColumn] = [:]
        for (name, col) in zip(t.columnNames, t.columns) {
            switch col {
            case .numeric(let values): columns[name] = .numeric(values)
            case .text(let values): columns[name] = .text(values)
            }
        }
        try self.init(name: t.name, columnNames: t.columnNames, columns: columns)
    }
}

public enum DatasetError: Error, Equatable, CustomStringConvertible {
    case empty
    case duplicateColumn(String)
    case rowWidth(row: Int, expected: Int, found: Int)
    case unterminatedQuote(row: Int)
    case unsupportedJSON(String)
    case invalidJSON(String)
    case raggedColumns
    case missingColumn(String)
    case nonNumericColumn(String)
    case unsupportedFormat(String)

    public var description: String {
        switch self {
        case .empty: return "Dataset has no header row"
        case .duplicateColumn(let c): return "Duplicate column '\(c)'"
        case .rowWidth(let r, let e, let f): return "Row \(r) has \(f) fields, expected \(e)"
        case .unterminatedQuote(let r): return "Unterminated quoted field starting on row \(r)"
        case .unsupportedJSON(let why): return "Unsupported JSON layout: \(why)"
        case .invalidJSON(let m): return "Invalid JSON: \(m)"
        case .raggedColumns: return "Columns have different lengths"
        case .missingColumn(let c): return "Column '\(c)' not found"
        case .nonNumericColumn(let c): return "Column '\(c)' is not numeric"
        case .unsupportedFormat(let ext): return "No loader for '.\(ext)' files"
        }
    }
}

extension DatasetError {
    init(_ core: CoreDatasetError) {
        switch core {
        case .Empty: self = .empty
        case .DuplicateColumn(let c): self = .duplicateColumn(c)
        case .RowWidth(let r, let e, let f): self = .rowWidth(row: Int(r), expected: Int(e), found: Int(f))
        case .UnterminatedQuote(let r): self = .unterminatedQuote(row: Int(r))
        case .UnsupportedJson(let w): self = .unsupportedJSON(w)
        case .InvalidJson(let m): self = .invalidJSON(m)
        case .RaggedColumns: self = .raggedColumns
        case .MissingColumn(let c): self = .missingColumn(c)
        case .NonNumericColumn(let c): self = .nonNumericColumn(c)
        case .UnsupportedFormat(let e): self = .unsupportedFormat(e)
        }
    }
}

/// Runs a Rust-core call and translates its error into `DatasetError`.
func withCore<T>(_ body: () throws -> T) throws -> T {
    do { return try body() } catch let e as CoreDatasetError { throw DatasetError(e) }
}
