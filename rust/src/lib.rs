//! `omni-dataset`: a Rust port of the dataset layer of the OmniData Swift package
//! (`Sources/OmniData/Dataset`): CSV/TSV/JSON loaders, column type inference, and the
//! vertex mapping that turns columns into GPU-ready `[x, y, z, value]` attributes.
//!
//! The Swift `OmniData` target stays the source of truth for the app until this crate is
//! wired in (see `RUST_MIGRATION.md`).

use std::path::Path;

pub mod csv;
pub mod dataset;
pub mod json;
pub mod vertex;

pub use csv::CsvLoader;
pub use dataset::{Column, DatasetError, TabularDataset};
pub use json::JsonLoader;
pub use vertex::VertexMapping;

/// Loads a file, choosing the loader from its extension (`csv`, `tsv`, `json`; case-insensitive).
/// The dataset is named after the file stem.
pub fn load_path(path: impl AsRef<Path>) -> Result<TabularDataset, DatasetError> {
    let path = path.as_ref();
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    // Check the format before touching the disk, as the Swift loader does.
    let loader: fn(&[u8], &str) -> Result<TabularDataset, DatasetError> = match ext.as_str() {
        "csv" => |d, n| CsvLoader::new(',').load_bytes(d, n),
        "tsv" => |d, n| CsvLoader::new('\t').load_bytes(d, n),
        "json" => |d, n| JsonLoader.load_bytes(d, n),
        other => return Err(DatasetError::UnsupportedFormat(other.to_string())),
    };
    let data = std::fs::read(path)?;
    loader(&data, name)
}
