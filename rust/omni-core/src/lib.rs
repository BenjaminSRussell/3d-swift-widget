//! Rust core for the HDTE widget stack: dataset loading, vertex mapping,
//! view/projection maths and grid-mesh generation. Exposed to Swift via UniFFI;
//! Swift keeps only the SwiftUI / Metal / WidgetKit shell.

pub mod dataset;
pub mod geometry;
pub mod mapping;
pub mod numerics;

uniffi::setup_scaffolding!();
