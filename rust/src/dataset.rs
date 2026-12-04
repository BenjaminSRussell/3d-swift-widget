//! In-memory column store shared by all loaders. Mirrors `Dataset.swift` in OmniData.
//!
//! Numeric columns are stored as `f32` (ready for GPU upload); everything else is text.

use std::collections::{HashMap, HashSet};
use std::ops::RangeInclusive;

use thiserror::Error;

/// A single named column.
#[derive(Debug, Clone, PartialEq)]
pub enum Column {
    Numeric(Vec<f32>),
    Text(Vec<String>),
}

impl Column {
    pub fn len(&self) -> usize {
        match self {
            Column::Numeric(v) => v.len(),
            Column::Text(v) => v.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The values if this column is numeric.
    pub fn floats(&self) -> Option<&[f32]> {
        match self {
            Column::Numeric(v) => Some(v),
            Column::Text(_) => None,
        }
    }
}

/// Equal-length named columns, produced by the loaders.
#[derive(Debug, Clone, PartialEq)]
pub struct TabularDataset {
    name: String,
    column_names: Vec<String>,
    columns: HashMap<String, Column>,
    row_count: usize,
}

impl TabularDataset {
    /// Builds a dataset, rejecting columns that are missing or of unequal length.
    pub fn new(
        name: impl Into<String>,
        column_names: Vec<String>,
        columns: HashMap<String, Column>,
    ) -> Result<Self, DatasetError> {
        let lengths: HashSet<usize> = column_names
            .iter()
            .filter_map(|c| columns.get(c).map(Column::len))
            .collect();
        let all_present = column_names.iter().all(|c| columns.contains_key(c));
        if lengths.len() > 1 || !all_present {
            return Err(DatasetError::RaggedColumns);
        }
        let row_count = lengths.into_iter().next().unwrap_or(0);
        Ok(Self {
            name: name.into(),
            column_names,
            columns,
            row_count,
        })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn column_names(&self) -> &[String] {
        &self.column_names
    }

    pub fn row_count(&self) -> usize {
        self.row_count
    }

    pub fn column(&self, name: &str) -> Option<&Column> {
        self.columns.get(name)
    }

    /// Float values for a numeric column, or `None` if it is missing or textual.
    pub fn floats(&self, name: &str) -> Option<&[f32]> {
        self.column(name)?.floats()
    }

    /// Inclusive min/max of a numeric column. NaN values are ignored (the Swift
    /// version compared them with `min()`, whose result with NaN is unspecified).
    pub fn range(&self, name: &str) -> Option<RangeInclusive<f32>> {
        let values = self.floats(name)?;
        let mut bounds: Option<(f32, f32)> = None;
        for &v in values.iter().filter(|v| !v.is_nan()) {
            bounds = Some(match bounds {
                None => (v, v),
                Some((lo, hi)) => (lo.min(v), hi.max(v)),
            });
        }
        bounds.map(|(lo, hi)| lo..=hi)
    }

    /// Builds columns from string cells. A column is numeric when it has at least one
    /// non-empty cell and every non-empty cell parses as a float; empty numeric cells become NaN.
    pub(crate) fn infer(
        name: &str,
        header: &[String],
        rows: &[Vec<String>],
    ) -> Result<Self, DatasetError> {
        let mut columns = HashMap::with_capacity(header.len());
        for (i, col) in header.iter().enumerate() {
            let cells: Vec<String> = rows
                .iter()
                .map(|r| r.get(i).map(|s| trim(s).to_string()).unwrap_or_default())
                .collect();
            let has_value = cells.iter().any(|c| !c.is_empty());
            let parsed: Option<Vec<f32>> = cells
                .iter()
                .map(|c| {
                    if c.is_empty() {
                        Some(f32::NAN)
                    } else {
                        c.parse::<f32>().ok()
                    }
                })
                .collect();
            let column = match parsed {
                Some(values) if has_value => Column::Numeric(values),
                _ => Column::Text(cells),
            };
            columns.insert(col.clone(), column);
        }
        Self::new(name, header.to_vec(), columns)
    }
}

/// Trims spaces and tabs, the same set as Foundation's `.whitespaces`.
pub(crate) fn trim(s: &str) -> &str {
    s.trim_matches(|c| c == ' ' || c == '\t')
}

#[derive(Debug, Error)]
pub enum DatasetError {
    #[error("Dataset has no header row")]
    Empty,
    #[error("Duplicate column '{0}'")]
    DuplicateColumn(String),
    #[error("Row {row} has {found} fields, expected {expected}")]
    RowWidth {
        row: usize,
        expected: usize,
        found: usize,
    },
    #[error("Unterminated quoted field starting on row {row}")]
    UnterminatedQuote { row: usize },
    #[error("Unsupported JSON layout: {0}")]
    UnsupportedJson(String),
    #[error("Columns have different lengths")]
    RaggedColumns,
    #[error("Column '{0}' not found")]
    MissingColumn(String),
    #[error("Column '{0}' is not numeric")]
    NonNumericColumn(String),
    #[error("No loader for '.{0}' files")]
    UnsupportedFormat(String),
    #[error("JSON parse error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}
