//! Dataset columns → per-vertex `(x, y, z, value)` attributes (port of `VertexMapping.swift`).

use crate::dataset::{CoreColumn, CoreDatasetError, CoreTable};

#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct Vertex4 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub w: f32,
}

fn column(t: &CoreTable, name: &str) -> Result<Vec<f32>, CoreDatasetError> {
    let idx = t
        .column_names
        .iter()
        .position(|n| n == name)
        .ok_or_else(|| CoreDatasetError::MissingColumn {
            column: name.to_string(),
        })?;
    match &t.columns[idx] {
        CoreColumn::Numeric { values } => Ok(values.clone()),
        CoreColumn::Text { .. } => Err(CoreDatasetError::NonNumericColumn {
            column: name.to_string(),
        }),
    }
}

/// Returns a scaler into `[lo, hi]`; identity when `normalize` is false, midpoint
/// when the finite range is degenerate.
fn scaler(v: &[f32], normalize: bool, lo: f32, hi: f32) -> impl Fn(f32) -> f32 {
    let mut mn = f32::INFINITY;
    let mut mx = f32::NEG_INFINITY;
    for &x in v.iter().filter(|x| x.is_finite()) {
        mn = mn.min(x);
        mx = mx.max(x);
    }
    let degenerate = mx <= mn;
    move |x| {
        if !normalize {
            x
        } else if degenerate {
            (lo + hi) / 2.0
        } else {
            lo + (x - mn) / (mx - mn) * (hi - lo)
        }
    }
}

/// Rows where any mapped column is non-finite are dropped. Positions normalise into
/// `[-1, 1]` and the value into `[0, 1]` unless `normalize` is false.
#[uniffi::export]
pub fn map_vertices(
    table: CoreTable,
    x: String,
    y: String,
    z: Option<String>,
    value: Option<String>,
    normalize: bool,
) -> Result<Vec<Vertex4>, CoreDatasetError> {
    let rows = table.row_count as usize;
    let xs = column(&table, &x)?;
    let ys = column(&table, &y)?;
    let zs = match &z {
        Some(n) => column(&table, n)?,
        None => vec![0.0; rows],
    };
    let vs = match &value {
        Some(n) => column(&table, n)?,
        None => vec![1.0; rows],
    };
    let sx = scaler(&xs, normalize, -1.0, 1.0);
    let sy = scaler(&ys, normalize, -1.0, 1.0);
    let sz = scaler(&zs, normalize, -1.0, 1.0);
    let sv = scaler(&vs, normalize, 0.0, 1.0);
    let mut out = Vec::with_capacity(rows);
    for i in 0..rows {
        let (a, b, c, d) = (xs[i], ys[i], zs[i], vs[i]);
        if !(a.is_finite() && b.is_finite() && c.is_finite() && d.is_finite()) {
            continue;
        }
        out.push(Vertex4 {
            x: sx(a),
            y: sy(b),
            z: if z.is_none() { 0.0 } else { sz(c) },
            w: if value.is_none() { 1.0 } else { sv(d) },
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dataset::load_by_extension;

    fn fixture() -> CoreTable {
        load_by_extension(
            "csv".into(),
            include_bytes!("../../../Tests/OmniDataTests/Fixtures/elevation_sample.csv").to_vec(),
            "e".into(),
        )
        .unwrap()
    }

    #[test]
    fn normalises_and_drops_nan_rows() {
        let v = map_vertices(
            fixture(),
            "lon".into(),
            "lat".into(),
            Some("elevation_m".into()),
            Some("temp_c".into()),
            true,
        )
        .unwrap();
        assert_eq!(v.len(), 4);
        assert!((v[0].x + 1.0).abs() < 1e-5 && (v[0].z - 1.0).abs() < 1e-5);
        assert!(v[0].w.abs() < 1e-5 && (v[3].w - 1.0).abs() < 1e-5);
    }

    #[test]
    fn raw_and_errors() {
        let raw = map_vertices(fixture(), "lon".into(), "lat".into(), None, None, false).unwrap();
        assert_eq!(raw.len(), 5);
        assert_eq!(
            raw[2],
            Vertex4 {
                x: -72.0,
                y: 41.78,
                z: 0.0,
                w: 1.0
            }
        );
        assert_eq!(
            map_vertices(fixture(), "station".into(), "lat".into(), None, None, true),
            Err(CoreDatasetError::NonNumericColumn {
                column: "station".into()
            })
        );
        assert_eq!(
            map_vertices(fixture(), "nope".into(), "lat".into(), None, None, true),
            Err(CoreDatasetError::MissingColumn {
                column: "nope".into()
            })
        );
    }
}
