//! Integration tests that run the same fixtures the Swift `DatasetLoaderTests` and
//! `VertexMapping` tests use, read from the Swift test tree so the data is not duplicated.

use std::path::PathBuf;

use omni_dataset::{load_path, Column, DatasetError, JsonLoader, VertexMapping};

fn fixture(name: &str, ext: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../Tests/OmniDataTests/Fixtures")
        .join(format!("{name}.{ext}"))
}

fn approx(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-5
}

#[test]
fn fixture_csv_rows_columns_and_types() {
    let ds = load_path(fixture("elevation_sample", "csv")).unwrap();
    assert_eq!(ds.name(), "elevation_sample");
    assert_eq!(ds.row_count(), 5);
    assert_eq!(
        ds.column_names(),
        &["station", "lon", "lat", "elevation_m", "temp_c"]
    );
    assert_eq!(
        ds.floats("elevation_m").unwrap(),
        &[512.5, 430.0, 120.25, 95.0, 388.75]
    );
    assert!(approx(ds.floats("lon").unwrap()[0], -72.10));
    assert_eq!(
        ds.column("station").unwrap(),
        &Column::Text(vec![
            "Summit, North".into(),
            "Ridge".into(),
            "Valley".into(),
            "Lake \"Clear\"".into(),
            "Mesa".into(),
        ])
    );
    let temp = ds.floats("temp_c").unwrap();
    assert_eq!(&temp[..4], &[8.25, 9.5, 12.75, 13.0]);
    assert!(
        temp[4].is_nan(),
        "empty numeric cell is NaN and the column stays numeric"
    );
    assert_eq!(ds.range("elevation_m"), Some(95.0..=512.5));
}

#[test]
fn fixture_json_table_matches_csv_values() {
    let ds = load_path(fixture("elevation_sample", "json")).unwrap();
    assert_eq!(ds.row_count(), 3);
    assert_eq!(ds.floats("elevation_m").unwrap(), &[512.5, 430.0, 120.25]);
    assert_eq!(ds.column("station").unwrap().len(), 3);
}

#[test]
fn vertex_mapping_on_fixture_normalises_and_drops_nan_rows() {
    let ds = load_path(fixture("elevation_sample", "csv")).unwrap();
    let verts = VertexMapping::new("lon", "lat")
        .with_z("elevation_m")
        .with_value("temp_c")
        .vertices(&ds)
        .unwrap();
    assert_eq!(verts.len(), 4, "Mesa has no temp_c");
    assert!(approx(verts[0][0], -1.0), "westmost lon maps to -1");
    assert!(approx(verts[0][2], 1.0), "highest elevation maps to 1");
    assert!(approx(verts[0][3], 0.0), "coldest maps to 0");
    assert!(approx(verts[3][3], 1.0), "warmest maps to 1");
    for v in &verts {
        assert!(
            (-1.0..=1.0).contains(&v[0])
                && (-1.0..=1.0).contains(&v[1])
                && (0.0..=1.0).contains(&v[3])
        );
    }

    let raw = VertexMapping::new("lon", "lat")
        .raw()
        .vertices(&ds)
        .unwrap();
    assert_eq!(raw.len(), 5);
    assert!(approx(raw[2][0], -72.0) && approx(raw[2][1], 41.78));
    assert_eq!(raw[2][2], 0.0);
    assert_eq!(raw[2][3], 1.0);

    assert!(matches!(
        VertexMapping::new("station", "lat").vertices(&ds),
        Err(DatasetError::NonNumericColumn(ref c)) if c == "station"
    ));
    assert!(matches!(
        VertexMapping::new("nope", "lat").vertices(&ds),
        Err(DatasetError::MissingColumn(ref c)) if c == "nope"
    ));
}

#[test]
fn unsupported_extension_is_rejected() {
    let err = load_path("/tmp/x.parquet").unwrap_err();
    assert!(matches!(err, DatasetError::UnsupportedFormat(ref e) if e == "parquet"));
}

#[test]
fn tsv_and_uppercase_extension_dispatch() {
    let dir = std::env::temp_dir().join(format!("omni-dataset-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("Sample.TSV");
    std::fs::write(&path, "a\tb\n1\t2\n").unwrap();
    let ds = load_path(&path).unwrap();
    assert_eq!(ds.name(), "Sample");
    assert_eq!(ds.floats("b"), Some(&[2.0][..]));
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn json_loader_accepts_bytes_from_fixture_directly() {
    let bytes = std::fs::read(fixture("elevation_sample", "json")).unwrap();
    let ds = JsonLoader.load_bytes(&bytes, "elevation_sample").unwrap();
    assert_eq!(ds.row_count(), 3);
}
