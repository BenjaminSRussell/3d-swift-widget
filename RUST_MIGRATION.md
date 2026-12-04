# Rust migration plan

This document covers how the Swift/Metal code in this repo can move to Rust, what this branch
delivers, and what stays where it is.

## Current stack

- **Swift package** (`Package.swift`, about 128 Swift files) for macOS 14+ and iOS. It has
  SwiftUI and RealityKit UI, WidgetKit widgets, and `os.Logger` diagnostics.
- **Metal** for GPU work: about 52 `.metal` shaders for compute (SPH/fluid, t-SNE, TDA,
  SDF, meshlets, post-processing), rendering (PBR, meshlets, volumetric), and the
  `OmniShaderTypes.h` header shared between Swift and Metal.
- **Data layer** in `Sources/OmniData`: RFC 4180 CSV/TSV parsing, JSON table loading,
  column type inference, and `VertexMapping` that turns columns into `[x, y, z, value]`
  vertices.
- **Build and tooling**: `Package.swift`, `compile_shaders.sh`, `Tools/*.sh`, and a stub
  meshlet generator in Python (`Tools/generate_meshlets.py`). CI runs on `macos-14`.
- **Docs**: a design outline under `Outline/` and a `README.md`.

## What converts to Rust, and why

| Component | Target | Why |
| --- | --- | --- |
| Dataset loaders and column model (`OmniData/Dataset`) | Rust library (this branch) | Pure data processing with no platform dependency. Parsing and type inference are where correctness bugs are most likely, and `cargo test` gives a fast loop. |
| `VertexMapping` (normalisation and NaN filtering) | Rust library (this branch) | Pure numeric code over columns. |
| Python `Tools/generate_meshlets.py` | Rust build tool | It is a stub. A Rust tool with `meshopt` bindings would replace it and remove the NumPy dependency from the build. |
| Shader build script (`build_shaders.sh`) | Rust build tool (`xtask`) | Small, and easier to test once it is Rust. It still has to call Apple's `metal` compiler, so it stays macOS-only. |
| Heavy CPU solvers (TDA / persistent homology, Mapper, t-SNE reference, octree) | Rust library, later phase | Good fit for `rayon` and `ndarray`. Currently in Swift and Metal. |

## What stays, and why

- **SwiftUI, RealityKit, WidgetKit and the app shell** stay in Swift. Rust has no
  first-party bindings for these, so moving them would mean rebuilding the UI in another
  framework.
- **Metal shaders** stay as `.metal`. Metal Shading Language is the only way to run them on
  the GPU through Metal, and a Rust crate (for example `wgpu` or `metal-rs`) would still need
  them, or their equivalent, in the same form. Shader-side logic can be checked from Rust
  through a shared header later.
- **`OmniShaderTypes.h`** stays as the single C header. Swift and Metal both read it. Rust can
  generate bindings from it with `bindgen` when the time comes.
- **Metal device, command and resource management** (`MetalContext`, `GPUWatchdog`,
  `ResilientDatasetScene`) stays in Swift until a Rust GPU layer is chosen. It depends on
  Apple APIs (`MTLCopyAllDevicesWithObserver`) with no Rust equivalent.

## Phase 1 (this branch, `rust-conversion`)

Delivered as a new crate at `rust/` (`omni-dataset`). The Swift sources are not changed.

- `CsvLoader`: RFC 4180 parser with a configurable delimiter (comma for CSV, tab for TSV),
  quoted fields, doubled-quote escapes, CRLF/LF/CR line endings, BOM stripping, blank-line
  skipping, and the same error cases as Swift (`RowWidth`, `DuplicateColumn`,
  `UnterminatedQuote`, `Empty`).
- `JsonLoader`: array-of-objects and `{"columns", "rows"}` layouts, with the same cell rules
  (null becomes empty, booleans stay text).
- `TabularDataset` with column type inference: a column is numeric when every non-empty cell
  parses; empty numeric cells become NaN.
- `VertexMapping`: range normalisation to `[-1, 1]` for positions and `[0, 1]` for values,
  NaN and infinite row dropping, and the same missing-column errors.
- `load_path`: loader selection by extension (`csv`, `tsv`, `json`, case-insensitive).

Tests: 21 unit tests in the modules and 6 integration tests in `rust/tests/fixtures.rs`. The
integration tests read the Swift fixtures from `Tests/OmniDataTests/Fixtures`, so both
implementations are checked against the same data.

Crates: `serde_json` for JSON, and `thiserror` for error types. CSV is hand-written because
the Swift parser's quoting rules are specific and the state machine is short. Swapping in the
`csv` crate is possible but would change edge-case behaviour, so it is left for a later
decision.

## Later phases

1. **Phase 2: Wire-in.** Build the Rust crate into the Swift app with a C ABI (`cbindgen`) or
   UniFFI, and replace `OmniData/Dataset` with calls into it. Run the Swift tests and the new
   Rust tests against the same fixtures in CI.
2. **Phase 3: Build tools.** Replace `Tools/generate_meshlets.py` and `Tools/build_shaders.sh`
   with an `xtask` crate. Use `meshopt` for meshlet generation.
3. **Phase 4: Solvers.** Port the topology and simulation CPU code (`HDTEPersistentHomology`,
   `HDTEMapper`, `HDTEDimensionalityReduction`, `OctreeNode`) to Rust, with parity tests
   against the Swift results on fixed inputs.
4. **Phase 5: Evaluate a Rust GPU layer.** Decide between `wgpu` and staying on Metal through
   a thin Rust wrapper. The decision depends on whether the target includes non-Apple
   platforms.

## Build and test

```bash
cd rust
cargo build
cargo test        # 27 tests: 21 unit, 6 integration
cargo fmt --check
cargo clippy --all-targets
```

The Swift side is unchanged and still builds with `swift build` and `swift test` on macOS.

## Risks

- **Behaviour drift.** The Rust loaders are a port, not a new design. Where Swift behaviour
  was unspecified (for example `min()` over NaN values), the Rust version makes an explicit
  choice, and that choice is documented in code. Parity needs checking on real datasets
  before Phase 2.
- **Float parsing.** Swift's `Float(String)` and Rust's `f32::from_str` accept nearly the same
  inputs, but not necessarily the same edge cases (hex floats, for example). Phase 2 should
  add a parity test over a corpus.
- **Swift tests not run here.** This branch was built and tested on Linux with
  `cargo test`. The Swift test suite requires macOS and Metal and was not run.
- **Shader drift.** Once the GPU code is in Rust, the `.metal` files and `OmniShaderTypes.h`
  must stay in sync. Generate bindings rather than copying struct layouts by hand.
- **Repository layout.** The crate lives under `rust/` so the Swift package is unaffected.
  If the team wants a Cargo workspace at the root later, move `rust/` then.
