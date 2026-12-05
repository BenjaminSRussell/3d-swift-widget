//! CSV / JSON loaders producing typed column stores (port of `DatasetLoaders.swift`).

use serde_json::Value;
use std::collections::HashSet;

/// A column: numeric columns are `f32` (GPU-ready), anything else is text.
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum CoreColumn {
    Numeric { values: Vec<f32> },
    Text { values: Vec<String> },
}

impl CoreColumn {
    pub fn len(&self) -> usize {
        match self {
            CoreColumn::Numeric { values } => values.len(),
            CoreColumn::Text { values } => values.len(),
        }
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// CoreColumn store; `columns[i]` belongs to `column_names[i]`.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CoreTable {
    pub name: String,
    pub column_names: Vec<String>,
    pub columns: Vec<CoreColumn>,
    pub row_count: u64,
}

#[derive(Debug, Clone, PartialEq, thiserror::Error, uniffi::Error)]
pub enum CoreDatasetError {
    #[error("Dataset has no header row")]
    Empty,
    #[error("Duplicate column '{column}'")]
    DuplicateColumn { column: String },
    #[error("Row {row} has {found} fields, expected {expected}")]
    RowWidth { row: u64, expected: u64, found: u64 },
    #[error("Unterminated quoted field starting on row {row}")]
    UnterminatedQuote { row: u64 },
    #[error("Unsupported JSON layout: {why}")]
    UnsupportedJson { why: String },
    #[error("Invalid JSON: {message}")]
    InvalidJson { message: String },
    #[error("Columns have different lengths")]
    RaggedColumns,
    #[error("CoreColumn '{column}' not found")]
    MissingColumn { column: String },
    #[error("CoreColumn '{column}' is not numeric")]
    NonNumericColumn { column: String },
    #[error("No loader for '.{ext}' files")]
    UnsupportedFormat { ext: String },
}

fn is_ws(c: char) -> bool {
    // Foundation's CharacterSet.whitespaces: Unicode Zs plus tab.
    c == '\t'
        || c == ' '
        || c == '\u{00A0}'
        || c == '\u{1680}'
        || ('\u{2000}'..='\u{200A}').contains(&c)
        || c == '\u{202F}'
        || c == '\u{205F}'
        || c == '\u{3000}'
}

fn trim_ws(s: &str) -> &str {
    s.trim_matches(is_ws)
}

/// Types columns: numeric when every non-empty cell parses as a number
/// (empty cells become NaN), otherwise text.
fn infer(
    name: &str,
    header: Vec<String>,
    rows: &[Vec<String>],
) -> Result<CoreTable, CoreDatasetError> {
    let mut columns = Vec::with_capacity(header.len());
    for i in 0..header.len() {
        let cells: Vec<String> = rows
            .iter()
            .map(|r| r.get(i).map_or(String::new(), |c| trim_ws(c).to_string()))
            .collect();
        let has_value = cells.iter().any(|c| !c.is_empty());
        let parsed: Vec<Option<f32>> = cells
            .iter()
            .map(|c| {
                if c.is_empty() {
                    Some(f32::NAN)
                } else {
                    parse_float(c)
                }
            })
            .collect();
        if has_value && parsed.iter().all(Option::is_some) {
            columns.push(CoreColumn::Numeric {
                values: parsed.into_iter().flatten().collect(),
            });
        } else {
            columns.push(CoreColumn::Text { values: cells });
        }
    }
    build_table(name, header, columns)
}

fn parse_float(s: &str) -> Option<f32> {
    // Swift's Float(String) rejects embedded whitespace and underscores; Rust does too.
    s.parse::<f32>().ok()
}

fn build_table(
    name: &str,
    header: Vec<String>,
    columns: Vec<CoreColumn>,
) -> Result<CoreTable, CoreDatasetError> {
    let counts: HashSet<usize> = columns.iter().map(CoreColumn::len).collect();
    if counts.len() > 1 {
        return Err(CoreDatasetError::RaggedColumns);
    }
    Ok(CoreTable {
        name: name.to_string(),
        column_names: header,
        columns,
        row_count: counts.into_iter().next().unwrap_or(0) as u64,
    })
}

#[derive(Clone, Copy, PartialEq)]
enum Tok {
    Ch(char),
    Crlf,
}

/// RFC 4180 parser matching the Swift original, including its CRLF-as-one-character
/// behaviour (a bare `\r` inside quotes does not advance the row counter).
fn parse_csv(text: &str, delimiter: char) -> Result<Vec<Vec<String>>, CoreDatasetError> {
    let mut toks = Vec::with_capacity(text.len());
    let mut it = text.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\r' && it.peek() == Some(&'\n') {
            it.next();
            toks.push(Tok::Crlf);
        } else {
            toks.push(Tok::Ch(c));
        }
    }

    let mut records: Vec<Vec<String>> = Vec::new();
    let mut record: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut quote_start_row = 1u64;
    let mut row = 1u64;

    fn end_record(records: &mut Vec<Vec<String>>, record: &mut Vec<String>, field: &mut String) {
        record.push(std::mem::take(field));
        if !(record.len() == 1 && record[0].is_empty()) {
            records.push(std::mem::take(record));
        } else {
            record.clear();
        }
    }

    let mut i = 0;
    while i < toks.len() {
        let t = toks[i];
        i += 1;
        let is_nl = matches!(t, Tok::Crlf | Tok::Ch('\n'));
        let push_tok = |f: &mut String| match t {
            Tok::Crlf => f.push_str("\r\n"),
            Tok::Ch(c) => f.push(c),
        };
        if in_quotes {
            if t == Tok::Ch('"') {
                if toks.get(i) == Some(&Tok::Ch('"')) {
                    field.push('"');
                    i += 1;
                } else {
                    in_quotes = false;
                }
            } else {
                if is_nl {
                    row += 1;
                }
                push_tok(&mut field);
            }
        } else if t == Tok::Ch('"') && field.is_empty() {
            in_quotes = true;
            quote_start_row = row;
        } else if t == Tok::Ch(delimiter) {
            record.push(std::mem::take(&mut field));
        } else if is_nl || t == Tok::Ch('\r') {
            end_record(&mut records, &mut record, &mut field);
            row += 1;
        } else {
            push_tok(&mut field);
        }
    }
    if in_quotes {
        return Err(CoreDatasetError::UnterminatedQuote {
            row: quote_start_row,
        });
    }
    if !field.is_empty() || !record.is_empty() {
        end_record(&mut records, &mut record, &mut field);
    }
    Ok(records)
}

#[uniffi::export]
pub fn load_csv(
    data: Vec<u8>,
    name: String,
    delimiter: String,
) -> Result<CoreTable, CoreDatasetError> {
    let delim = delimiter.chars().next().unwrap_or(',');
    let lossy = String::from_utf8_lossy(&data);
    let text = lossy.strip_prefix('\u{FEFF}').unwrap_or(&lossy);
    let mut records = parse_csv(text, delim)?;
    if records.is_empty() {
        return Err(CoreDatasetError::Empty);
    }
    let header: Vec<String> = records
        .remove(0)
        .iter()
        .map(|h| trim_ws(h).to_string())
        .collect();
    let mut seen = HashSet::new();
    for h in &header {
        if !seen.insert(h.clone()) {
            return Err(CoreDatasetError::DuplicateColumn { column: h.clone() });
        }
    }
    for (i, r) in records.iter().enumerate() {
        if r.len() != header.len() {
            return Err(CoreDatasetError::RowWidth {
                row: i as u64 + 2,
                expected: header.len() as u64,
                found: r.len() as u64,
            });
        }
    }
    infer(&name, header, &records)
}

/// C `printf("%.16g")`.
fn format_g16(f: f64) -> String {
    if f == 0.0 {
        return if f.is_sign_negative() {
            "-0".into()
        } else {
            "0".into()
        };
    }
    if !f.is_finite() {
        return f.to_string();
    }
    // 16 significant digits: d.ddddddddddddddd e X
    let sci = format!("{:.15e}", f);
    let (mant, exp) = sci.split_once('e').unwrap_or((&sci, "0"));
    let x: i32 = exp.parse().unwrap_or(0);
    let trim = |s: &str| -> String {
        if s.contains('.') {
            s.trim_end_matches('0').trim_end_matches('.').to_string()
        } else {
            s.to_string()
        }
    };
    if !(-4..16).contains(&x) {
        let sign = if x < 0 { '-' } else { '+' };
        format!("{}e{}{:02}", trim(mant), sign, x.abs())
    } else {
        let decimals = (15 - x).max(0) as usize;
        trim(&format!("{:.*}", decimals, f))
    }
}

fn json_cell(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Bool(b)) => b.to_string(),
        Some(Value::Number(n)) => {
            // Mirror Foundation's NSNumber.stringValue (verified by parity tests on macOS CI):
            // integer tokens print exactly; doubles print like C's "%.16g".
            if let Some(i) = n.as_i64() {
                i.to_string()
            } else if let Some(u) = n.as_u64() {
                u.to_string()
            } else {
                n.as_f64().map_or_else(|| n.to_string(), format_g16)
            }
        }
        Some(other) => other.to_string(),
    }
}

#[uniffi::export]
pub fn load_json(data: Vec<u8>, name: String) -> Result<CoreTable, CoreDatasetError> {
    let root: Value = serde_json::from_slice(&data).map_err(|e| CoreDatasetError::InvalidJson {
        message: e.to_string(),
    })?;
    match &root {
        Value::Array(items) if items.iter().all(Value::is_object) => {
            let mut header: Vec<String> = Vec::new();
            let mut seen = HashSet::new();
            // serde_json's default map is sorted, matching the Swift loader's sorted-key order.
            for obj in items.iter().filter_map(Value::as_object) {
                for k in obj.keys() {
                    if seen.insert(k.clone()) {
                        header.push(k.clone());
                    }
                }
            }
            if header.is_empty() {
                return Err(CoreDatasetError::Empty);
            }
            let rows: Vec<Vec<String>> = items
                .iter()
                .filter_map(Value::as_object)
                .map(|o| header.iter().map(|k| json_cell(o.get(k))).collect())
                .collect();
            infer(&name, header, &rows)
        }
        Value::Object(table) => {
            let header: Option<Vec<String>> = table
                .get("columns")
                .and_then(Value::as_array)
                .and_then(|a| a.iter().map(|v| v.as_str().map(str::to_string)).collect());
            let rows: Option<Vec<&Vec<Value>>> = table
                .get("rows")
                .and_then(Value::as_array)
                .and_then(|a| a.iter().map(Value::as_array).collect());
            let (Some(header), Some(rows)) = (header, rows) else {
                return Err(CoreDatasetError::UnsupportedJson {
                    why: "expected {\"columns\": [...], \"rows\": [[...]]}".into(),
                });
            };
            if header.is_empty() {
                return Err(CoreDatasetError::Empty);
            }
            for (i, r) in rows.iter().enumerate() {
                if r.len() != header.len() {
                    return Err(CoreDatasetError::RowWidth {
                        row: i as u64 + 1,
                        expected: header.len() as u64,
                        found: r.len() as u64,
                    });
                }
            }
            let cells: Vec<Vec<String>> = rows
                .iter()
                .map(|r| r.iter().map(|v| json_cell(Some(v))).collect())
                .collect();
            infer(&name, header, &cells)
        }
        _ => Err(CoreDatasetError::UnsupportedJson {
            why: "top level must be an array of objects or a columns/rows table".into(),
        }),
    }
}

/// Dispatches on the file extension (`csv`, `tsv`, `json`), case-insensitive.
#[uniffi::export]
pub fn load_by_extension(
    ext: String,
    data: Vec<u8>,
    name: String,
) -> Result<CoreTable, CoreDatasetError> {
    match ext.to_lowercase().as_str() {
        "csv" => load_csv(data, name, ",".into()),
        "tsv" => load_csv(data, name, "\t".into()),
        "json" => load_json(data, name),
        e => Err(CoreDatasetError::UnsupportedFormat { ext: e.to_string() }),
    }
}

/// Checks that a loader exists for `ext` without touching any data.
#[uniffi::export]
pub fn validate_extension(ext: String) -> Result<(), CoreDatasetError> {
    match ext.to_lowercase().as_str() {
        "csv" | "tsv" | "json" => Ok(()),
        e => Err(CoreDatasetError::UnsupportedFormat { ext: e.to_string() }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn csv(s: &str) -> Result<CoreTable, CoreDatasetError> {
        load_csv(s.as_bytes().to_vec(), "t".into(), ",".into())
    }

    #[test]
    fn fixture_csv() {
        let t = load_by_extension(
            "csv".into(),
            include_bytes!("../../../Tests/OmniDataTests/Fixtures/elevation_sample.csv").to_vec(),
            "elevation_sample".into(),
        )
        .unwrap();
        assert_eq!(t.row_count, 5);
        assert_eq!(
            t.column_names,
            ["station", "lon", "lat", "elevation_m", "temp_c"]
        );
        assert_eq!(
            t.columns[3],
            CoreColumn::Numeric {
                values: vec![512.5, 430.0, 120.25, 95.0, 388.75]
            }
        );
        assert_eq!(
            t.columns[0],
            CoreColumn::Text {
                values: ["Summit, North", "Ridge", "Valley", "Lake \"Clear\"", "Mesa"]
                    .map(String::from)
                    .to_vec()
            }
        );
        let CoreColumn::Numeric { values } = &t.columns[4] else {
            panic!()
        };
        assert!(values[4].is_nan());
    }

    #[test]
    fn crlf_blank_lines_bom_multiline() {
        let t = csv("\u{FEFF}a,b\r\n1,2\r\n\r\n3,\"multi\nline\"\r\n").unwrap();
        assert_eq!(t.row_count, 2);
        assert_eq!(
            t.columns[0],
            CoreColumn::Numeric {
                values: vec![1.0, 3.0]
            }
        );
        assert_eq!(
            t.columns[1],
            CoreColumn::Text {
                values: vec!["2".into(), "multi\nline".into()]
            }
        );
    }

    #[test]
    fn csv_errors() {
        assert_eq!(
            csv("a,b\n1\n"),
            Err(CoreDatasetError::RowWidth {
                row: 2,
                expected: 2,
                found: 1
            })
        );
        assert_eq!(
            csv("a,a\n1,2\n"),
            Err(CoreDatasetError::DuplicateColumn { column: "a".into() })
        );
        assert_eq!(
            csv("a\n\"oops\n"),
            Err(CoreDatasetError::UnterminatedQuote { row: 2 })
        );
        assert_eq!(csv(""), Err(CoreDatasetError::Empty));
        assert_eq!(
            load_by_extension("parquet".into(), vec![], "x".into()),
            Err(CoreDatasetError::UnsupportedFormat {
                ext: "parquet".into()
            })
        );
    }

    #[test]
    fn g16_formatting() {
        for (f, want) in [
            (0.30000000000000004, "0.3"),
            (1e16, "1e+16"),
            (1e15, "1000000000000000"),
            (1e-5, "1e-05"),
            (1.5e300, "1.5e+300"),
            (-0.0, "-0"),
            (430.0, "430"),
            (512.5, "512.5"),
            (0.1, "0.1"),
            (1e21, "1e+21"),
            (2.5e-3, "0.0025"),
            (123456789.0, "123456789"),
            (6.25159, "6.25159"),
        ] {
            assert_eq!(format_g16(f), want, "{f}");
        }
    }

    #[test]
    fn json_layouts() {
        let t = load_json(
            br#"[{"x": 1, "y": 2.5, "tag": "a", "ok": true}, {"x": 3, "y": -1, "tag": "b", "ok": false}]"#.to_vec(),
            "o".into(),
        )
        .unwrap();
        assert_eq!(t.column_names, ["ok", "tag", "x", "y"]);
        assert_eq!(
            t.columns[0],
            CoreColumn::Text {
                values: vec!["true".into(), "false".into()]
            }
        );
        assert_eq!(
            t.columns[2],
            CoreColumn::Numeric {
                values: vec![1.0, 3.0]
            }
        );
        let t = load_json(
            include_bytes!("../../../Tests/OmniDataTests/Fixtures/elevation_sample.json").to_vec(),
            "e".into(),
        )
        .unwrap();
        assert_eq!(t.row_count, 3);
        assert_eq!(
            t.columns[3],
            CoreColumn::Numeric {
                values: vec![512.5, 430.0, 120.25]
            }
        );
        assert!(matches!(
            load_json(b"5".to_vec(), "x".into()),
            Err(CoreDatasetError::UnsupportedJson { .. })
        ));
        assert!(matches!(
            load_json(b"{".to_vec(), "x".into()),
            Err(CoreDatasetError::InvalidJson { .. })
        ));
    }
}
