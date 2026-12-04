//! RFC 4180 CSV/TSV loader. Mirrors `CSVDatasetLoader` in OmniData.
//!
//! The first row is the header, fields may be quoted (`"a, b"`), quotes are escaped by
//! doubling (`""`), CRLF / LF / CR line endings are accepted, and blank lines are ignored.

use std::collections::HashSet;

use crate::dataset::{trim, DatasetError, TabularDataset};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CsvLoader {
    pub delimiter: char,
}

impl Default for CsvLoader {
    fn default() -> Self {
        Self { delimiter: ',' }
    }
}

impl CsvLoader {
    pub fn new(delimiter: char) -> Self {
        Self { delimiter }
    }

    /// Loads from raw bytes. Invalid UTF-8 is replaced, as the Swift loader does.
    pub fn load_bytes(&self, data: &[u8], name: &str) -> Result<TabularDataset, DatasetError> {
        self.load_str(&String::from_utf8_lossy(data), name)
    }

    pub fn load_str(&self, text: &str, name: &str) -> Result<TabularDataset, DatasetError> {
        let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
        let mut records = self.parse(text)?;
        if records.is_empty() {
            return Err(DatasetError::Empty);
        }
        let header: Vec<String> = records
            .remove(0)
            .iter()
            .map(|h| trim(h).to_string())
            .collect();
        let mut seen = HashSet::new();
        for h in &header {
            if !seen.insert(h.as_str()) {
                return Err(DatasetError::DuplicateColumn(h.clone()));
            }
        }
        for (i, r) in records.iter().enumerate() {
            if r.len() != header.len() {
                return Err(DatasetError::RowWidth {
                    row: i + 2,
                    expected: header.len(),
                    found: r.len(),
                });
            }
        }
        TabularDataset::infer(name, &header, &records)
    }

    /// Splits text into records of raw (unconverted) fields.
    pub fn parse(&self, text: &str) -> Result<Vec<Vec<String>>, DatasetError> {
        let chars: Vec<char> = text.chars().collect();
        let mut records: Vec<Vec<String>> = Vec::new();
        let mut record: Vec<String> = Vec::new();
        let mut field = String::new();
        let mut in_quotes = false;
        let mut quote_start_row = 1usize;
        let mut row = 1usize;
        let mut i = 0usize;

        while i < chars.len() {
            let c = chars[i];
            let is_newline = c == '\n' || c == '\r';
            // A CRLF pair is one line break, as it is one grapheme in Swift.
            let newline_len = if c == '\r' && chars.get(i + 1) == Some(&'\n') {
                2
            } else {
                1
            };

            if in_quotes {
                if c == '"' {
                    if chars.get(i + 1) == Some(&'"') {
                        field.push('"');
                        i += 2;
                    } else {
                        in_quotes = false;
                        i += 1;
                    }
                    continue;
                }
                if c == '\n' || newline_len == 2 {
                    row += 1;
                }
                if is_newline {
                    field.extend(&chars[i..i + newline_len]);
                    i += newline_len;
                } else {
                    field.push(c);
                    i += 1;
                }
            } else if c == '"' && field.is_empty() {
                in_quotes = true;
                quote_start_row = row;
                i += 1;
            } else if c == self.delimiter {
                record.push(std::mem::take(&mut field));
                i += 1;
            } else if is_newline {
                end_record(&mut records, &mut record, &mut field);
                row += 1;
                i += newline_len;
            } else {
                field.push(c);
                i += 1;
            }
        }

        if in_quotes {
            return Err(DatasetError::UnterminatedQuote {
                row: quote_start_row,
            });
        }
        if !field.is_empty() || !record.is_empty() {
            end_record(&mut records, &mut record, &mut field);
        }
        Ok(records)
    }
}

fn end_record(records: &mut Vec<Vec<String>>, record: &mut Vec<String>, field: &mut String) {
    record.push(std::mem::take(field));
    // A blank line is a single empty field: skip it.
    if !(record.len() == 1 && record[0].is_empty()) {
        records.push(std::mem::take(record));
    } else {
        record.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dataset::DatasetError;

    #[test]
    fn crlf_blank_lines_bom_and_multiline_fields() {
        let csv = "\u{FEFF}a,b\r\n1,2\r\n\r\n3,\"multi\nline\"\r\n";
        let ds = CsvLoader::default().load_str(csv, "t").unwrap();
        assert_eq!(ds.row_count(), 2);
        assert_eq!(ds.floats("a"), Some(&[1.0, 3.0][..]));
        assert_eq!(
            ds.column("b").unwrap(),
            &crate::dataset::Column::Text(vec!["2".into(), "multi\nline".into()])
        );
    }

    #[test]
    fn quoted_fields_and_escaped_quotes() {
        let rows = CsvLoader::default()
            .parse("x,\"a, b\",\"q \"\"z\"\"\"\n")
            .unwrap();
        assert_eq!(
            rows,
            vec![vec!["x".to_string(), "a, b".into(), "q \"z\"".into()]]
        );
    }

    #[test]
    fn tsv_uses_tab_delimiter() {
        let ds = CsvLoader::new('\t')
            .load_str("a\tb\n1\t2.5\n", "t")
            .unwrap();
        assert_eq!(ds.floats("b"), Some(&[2.5][..]));
    }

    #[test]
    fn lone_cr_is_a_line_break() {
        let rows = CsvLoader::default().parse("a,b\r1,2\r").unwrap();
        assert_eq!(rows.len(), 2);
    }

    #[test]
    fn row_width_error_reports_file_line() {
        let err = CsvLoader::default().load_str("a,b\n1\n", "t").unwrap_err();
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
    fn duplicate_column_error() {
        let err = CsvLoader::default()
            .load_str("a,a\n1,2\n", "t")
            .unwrap_err();
        assert!(matches!(err, DatasetError::DuplicateColumn(ref c) if c == "a"));
    }

    #[test]
    fn unterminated_quote_reports_start_row() {
        let err = CsvLoader::default()
            .load_str("a\n\"oops\n", "t")
            .unwrap_err();
        assert!(matches!(err, DatasetError::UnterminatedQuote { row: 2 }));
    }

    #[test]
    fn empty_input_is_an_error() {
        let err = CsvLoader::default().load_bytes(b"", "t").unwrap_err();
        assert!(matches!(err, DatasetError::Empty));
    }

    #[test]
    fn header_whitespace_is_trimmed_and_empty_numeric_cell_is_nan() {
        let ds = CsvLoader::default()
            .load_str(" a , b \n1,\n3,4\n", "t")
            .unwrap();
        assert_eq!(ds.column_names(), &["a".to_string(), "b".to_string()]);
        let b = ds.floats("b").unwrap();
        assert!(b[0].is_nan());
        assert_eq!(b[1], 4.0);
    }
}
