//! JSON loader. Mirrors `JSONDatasetLoader` in OmniData.
//!
//! Accepts either an array of flat objects (`[{"x": 1, "label": "a"}, ...]`) or a column
//! layout (`{"columns": ["x", "label"], "rows": [[1, "a"], ...]}`). Column order for the
//! object form follows first appearance, with keys sorted inside each object, so output is
//! deterministic. Missing keys become empty cells.

use std::collections::HashSet;

use serde_json::Value;

use crate::dataset::{DatasetError, TabularDataset};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct JsonLoader;

impl JsonLoader {
    pub fn load_bytes(&self, data: &[u8], name: &str) -> Result<TabularDataset, DatasetError> {
        let root: Value = serde_json::from_slice(data)?;
        self.load_value(&root, name)
    }

    pub fn load_str(&self, text: &str, name: &str) -> Result<TabularDataset, DatasetError> {
        let root: Value = serde_json::from_str(text)?;
        self.load_value(&root, name)
    }

    pub fn load_value(&self, root: &Value, name: &str) -> Result<TabularDataset, DatasetError> {
        if let Some(objects) = as_object_array(root) {
            let mut header: Vec<String> = Vec::new();
            let mut seen: HashSet<&str> = HashSet::new();
            for obj in &objects {
                let mut keys: Vec<&String> = obj.keys().collect();
                keys.sort();
                for k in keys {
                    if seen.insert(k.as_str()) {
                        header.push(k.clone());
                    }
                }
            }
            if header.is_empty() {
                return Err(DatasetError::Empty);
            }
            let rows: Vec<Vec<String>> = objects
                .iter()
                .map(|obj| header.iter().map(|k| cell(obj.get(k))).collect())
                .collect();
            return TabularDataset::infer(name, &header, &rows);
        }

        if let Value::Object(table) = root {
            let (Some(columns), Some(rows)) = (table.get("columns"), table.get("rows")) else {
                return Err(unsupported(
                    "expected {\"columns\": [...], \"rows\": [[...]]}",
                ));
            };
            let header = string_array(columns)
                .ok_or_else(|| unsupported("expected {\"columns\": [...], \"rows\": [[...]]}"))?;
            let rows = rows
                .as_array()
                .ok_or_else(|| unsupported("expected {\"columns\": [...], \"rows\": [[...]]}"))?;
            if header.is_empty() {
                return Err(DatasetError::Empty);
            }
            let mut out: Vec<Vec<String>> = Vec::with_capacity(rows.len());
            for (i, r) in rows.iter().enumerate() {
                let cells = r.as_array().ok_or_else(|| {
                    unsupported("expected {\"columns\": [...], \"rows\": [[...]]}")
                })?;
                if cells.len() != header.len() {
                    return Err(DatasetError::RowWidth {
                        row: i + 1,
                        expected: header.len(),
                        found: cells.len(),
                    });
                }
                out.push(cells.iter().map(|v| cell(Some(v))).collect());
            }
            return TabularDataset::infer(name, &header, &out);
        }

        Err(unsupported(
            "top level must be an array of objects or a columns/rows table",
        ))
    }
}

fn unsupported(why: &str) -> DatasetError {
    DatasetError::UnsupportedJson(why.to_string())
}

/// `Some(objects)` only when the value is an array whose elements are all objects.
fn as_object_array(root: &Value) -> Option<Vec<&serde_json::Map<String, Value>>> {
    let items = root.as_array()?;
    items.iter().map(Value::as_object).collect()
}

fn string_array(v: &Value) -> Option<Vec<String>> {
    v.as_array()?
        .iter()
        .map(|s| s.as_str().map(str::to_string))
        .collect()
}

/// Converts a JSON value to a cell. Null and absent values become empty text,
/// booleans become `true` / `false` (kept as text so they never read as 0/1),
/// numbers keep their JSON spelling, and nested arrays or objects are kept as JSON text.
fn cell(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Bool(b)) => b.to_string(),
        Some(Value::Number(n)) => n.to_string(),
        Some(other) => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dataset::Column;

    #[test]
    fn array_of_objects_with_bools_and_mixed_types() {
        let json = r#"[{"x": 1, "y": 2.5, "tag": "a", "ok": true}, {"x": 3, "y": -1, "tag": "b", "ok": false}]"#;
        let ds = JsonLoader.load_str(json, "objs").unwrap();
        assert_eq!(ds.row_count(), 2);
        assert_eq!(ds.floats("x"), Some(&[1.0, 3.0][..]));
        assert_eq!(ds.floats("y"), Some(&[2.5, -1.0][..]));
        assert_eq!(
            ds.column("ok").unwrap(),
            &Column::Text(vec!["true".into(), "false".into()])
        );
    }

    #[test]
    fn missing_keys_and_null_become_empty_cells() {
        let ds = JsonLoader
            .load_str(r#"[{"a": 1, "b": null}, {"a": 2}]"#, "t")
            .unwrap();
        let b = ds.floats("b");
        assert!(
            b.is_none(),
            "empty cells only are not numeric, so b is text"
        );
        assert_eq!(
            ds.column("b").unwrap(),
            &Column::Text(vec![String::new(), String::new()])
        );
    }

    #[test]
    fn column_order_is_first_appearance_with_sorted_keys() {
        let ds = JsonLoader
            .load_str(r#"[{"b": 1, "a": 2}, {"c": 3, "a": 4}]"#, "t")
            .unwrap();
        assert_eq!(
            ds.column_names(),
            &["a".to_string(), "b".into(), "c".into()]
        );
    }

    #[test]
    fn columns_and_rows_layout() {
        let json = r#"{"columns": ["station", "elev"], "rows": [["Summit, North", 512.5], ["Ridge", 430]]}"#;
        let ds = JsonLoader.load_str(json, "t").unwrap();
        assert_eq!(ds.row_count(), 2);
        assert_eq!(ds.floats("elev"), Some(&[512.5, 430.0][..]));
    }

    #[test]
    fn columns_rows_width_error_uses_one_based_row() {
        let err = JsonLoader
            .load_str(r#"{"columns": ["a", "b"], "rows": [[1, 2], [3]]}"#, "t")
            .unwrap_err();
        assert!(matches!(
            err,
            DatasetError::RowWidth {
                row: 2,
                expected: 2,
                found: 1
            }
        ));
    }

    #[test]
    fn unsupported_top_level_shapes() {
        assert!(matches!(
            JsonLoader.load_str("42", "t"),
            Err(DatasetError::UnsupportedJson(_))
        ));
        assert!(matches!(
            JsonLoader.load_str(r#"[1, 2]"#, "t"),
            Err(DatasetError::UnsupportedJson(_))
        ));
        assert!(matches!(
            JsonLoader.load_str(r#"{"columns": "a", "rows": []}"#, "t"),
            Err(DatasetError::UnsupportedJson(_))
        ));
    }

    #[test]
    fn empty_array_is_empty_error() {
        assert!(matches!(
            JsonLoader.load_str("[]", "t"),
            Err(DatasetError::Empty)
        ));
    }

    #[test]
    fn malformed_json_is_a_parse_error() {
        assert!(matches!(
            JsonLoader.load_str("[{", "t"),
            Err(DatasetError::Json(_))
        ));
    }
}
