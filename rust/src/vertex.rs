//! Maps dataset columns to per-vertex attributes. Mirrors `VertexMapping.swift` in OmniData.
//!
//! Each vertex is `[x, y, z, w]`: `xyz` is position and `w` is a scalar value for a transfer
//! function. Unless `normalize` is false, positions go to `[-1, 1]` and the value to `[0, 1]`.

use crate::dataset::{DatasetError, TabularDataset};

#[derive(Debug, Clone, PartialEq)]
pub struct VertexMapping {
    pub x: String,
    pub y: String,
    pub z: Option<String>,
    pub value: Option<String>,
    pub normalize: bool,
}

impl VertexMapping {
    pub fn new(x: impl Into<String>, y: impl Into<String>) -> Self {
        Self {
            x: x.into(),
            y: y.into(),
            z: None,
            value: None,
            normalize: true,
        }
    }

    pub fn with_z(mut self, z: impl Into<String>) -> Self {
        self.z = Some(z.into());
        self
    }

    pub fn with_value(mut self, value: impl Into<String>) -> Self {
        self.value = Some(value.into());
        self
    }

    pub fn raw(mut self) -> Self {
        self.normalize = false;
        self
    }

    /// Rows where any mapped value is non-finite (NaN or infinite) are dropped.
    pub fn vertices(&self, ds: &TabularDataset) -> Result<Vec<[f32; 4]>, DatasetError> {
        let xs = numeric(ds, &self.x)?;
        let ys = numeric(ds, &self.y)?;
        let zs = match &self.z {
            Some(n) => Some(numeric(ds, n)?),
            None => None,
        };
        let vs = match &self.value {
            Some(n) => Some(numeric(ds, n)?),
            None => None,
        };

        let sx = scaler(xs, -1.0, 1.0, self.normalize);
        let sy = scaler(ys, -1.0, 1.0, self.normalize);
        let sz = zs.map(|z| scaler(z, -1.0, 1.0, self.normalize));
        let sv = vs.map(|v| scaler(v, 0.0, 1.0, self.normalize));

        let mut out = Vec::with_capacity(ds.row_count());
        for i in 0..ds.row_count() {
            let x = xs[i];
            let y = ys[i];
            let z = zs.map_or(0.0, |z| z[i]);
            let v = vs.map_or(1.0, |v| v[i]);
            if !(x.is_finite() && y.is_finite() && z.is_finite() && v.is_finite()) {
                continue;
            }
            let z_out = sz.as_ref().map_or(0.0, |f| f(z));
            let v_out = sv.as_ref().map_or(1.0, |f| f(v));
            out.push([sx(x), sy(y), z_out, v_out]);
        }
        Ok(out)
    }
}

fn numeric<'a>(ds: &'a TabularDataset, name: &str) -> Result<&'a [f32], DatasetError> {
    let column = ds
        .column(name)
        .ok_or_else(|| DatasetError::MissingColumn(name.to_string()))?;
    column
        .floats()
        .ok_or_else(|| DatasetError::NonNumericColumn(name.to_string()))
}

/// Linear map from the finite range of `values` onto `[lo, hi]`. A constant or empty column
/// maps to the midpoint. With `normalize` false the function is the identity.
fn scaler(values: &[f32], lo: f32, hi: f32, normalize: bool) -> impl Fn(f32) -> f32 {
    let bounds = finite_bounds(values).filter(|(mn, mx)| mx > mn);
    move |v| {
        if !normalize {
            return v;
        }
        match bounds {
            Some((mn, mx)) => lo + (v - mn) / (mx - mn) * (hi - lo),
            None => (lo + hi) / 2.0,
        }
    }
}

fn finite_bounds(values: &[f32]) -> Option<(f32, f32)> {
    values
        .iter()
        .copied()
        .filter(|v| v.is_finite())
        .fold(None, |acc, v| match acc {
            None => Some((v, v)),
            Some((lo, hi)) => Some((lo.min(v), hi.max(v))),
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::csv::CsvLoader;

    fn ds(csv: &str) -> TabularDataset {
        CsvLoader::default().load_str(csv, "t").unwrap()
    }

    #[test]
    fn normalises_and_drops_rows_with_nan() {
        let d = ds("name,x,y,z,v\na,0,0,10,1\nb,10,5,20,\nc,5,10,30,3\n");
        let verts = VertexMapping::new("x", "y")
            .with_z("z")
            .with_value("v")
            .vertices(&d)
            .unwrap();
        // Row b has no v (NaN) and is dropped.
        assert_eq!(verts.len(), 2);
        assert_eq!(verts[0], [-1.0, -1.0, -1.0, 0.0]);
        // Row c: x range is 0..10 so 5 maps to 0; y, z span 0..10 and 10..30 so 10 and 30 map to 1.
        assert_eq!(verts[1], [0.0, 1.0, 1.0, 1.0]);
    }

    #[test]
    fn raw_mode_keeps_values_and_defaults_missing_channels() {
        let d = ds("lon,lat\n-72.0,41.78\n-71.5,41.9\n");
        let raw = VertexMapping::new("lon", "lat").raw().vertices(&d).unwrap();
        assert_eq!(raw.len(), 2);
        assert_eq!(raw[0], [-72.0, 41.78, 0.0, 1.0]);
    }

    #[test]
    fn constant_column_maps_to_midpoint() {
        let d = ds("x,y\n4,1\n4,2\n");
        let verts = VertexMapping::new("x", "y").vertices(&d).unwrap();
        assert_eq!(verts[0][0], 0.0);
        assert_eq!(verts[1][0], 0.0);
    }

    #[test]
    fn errors_for_missing_and_textual_columns() {
        let d = ds("station,lat\nA,1\n");
        assert!(matches!(
            VertexMapping::new("station", "lat").vertices(&d),
            Err(DatasetError::NonNumericColumn(ref c)) if c == "station"
        ));
        assert!(matches!(
            VertexMapping::new("nope", "lat").vertices(&d),
            Err(DatasetError::MissingColumn(ref c)) if c == "nope"
        ));
    }
}
