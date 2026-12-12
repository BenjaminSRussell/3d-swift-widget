import Foundation
import OmniRustCore

// All parsing lives in the Rust core (`rust/omni-core`); these are thin Swift entry points.

public protocol DatasetLoader {
    func load(data: Data, name: String) throws -> TabularDataset
}

public extension DatasetLoader {
    func load(contentsOf url: URL) throws -> TabularDataset {
        try load(data: Data(contentsOf: url), name: url.deletingPathExtension().lastPathComponent)
    }
}

/// Picks a loader from the file extension (`.csv`, `.tsv`, `.json`).
public enum DatasetLoading {
    public static func load(contentsOf url: URL) throws -> TabularDataset {
        let ext = url.pathExtension
        try withCore { try validateExtension(ext: ext) }
        let data = try Data(contentsOf: url)
        let name = url.deletingPathExtension().lastPathComponent
        return try TabularDataset(core: withCore { try loadByExtension(ext: ext, data: data, name: name) })
    }
}

/// RFC 4180 CSV: first row is the header, quoted fields, doubled-quote escapes, CRLF/LF, blank lines ignored.
public struct CSVDatasetLoader: DatasetLoader {
    public var delimiter: Character

    public init(delimiter: Character = ",") { self.delimiter = delimiter }

    public func load(data: Data, name: String) throws -> TabularDataset {
        let d = String(delimiter)
        return try TabularDataset(core: withCore { try loadCsv(data: data, name: name, delimiter: d) })
    }
}

/// Array of flat objects or `{"columns": [...], "rows": [[...]]}`.
public struct JSONDatasetLoader: DatasetLoader {
    public init() {}

    public func load(data: Data, name: String) throws -> TabularDataset {
        try TabularDataset(core: withCore { try loadJson(data: data, name: name) })
    }
}
