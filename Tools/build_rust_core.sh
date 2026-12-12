#!/usr/bin/env bash
# Builds the Rust core and generates the UniFFI Swift bindings.
# Outputs (git-ignored): .build-rust/lib/libomni_core.a, Sources/OmniRustCore/omni_core.swift,
# Sources/omni_coreFFI/include/omni_coreFFI.h. Run before `swift build` / `xcodebuild`.
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build -p omni_core --release
case "$(uname)" in Darwin) DYLIB=libomni_core.dylib ;; *) DYLIB=libomni_core.so ;; esac
mkdir -p .build-rust/lib .build-rust/gen
cp target/release/libomni_core.a .build-rust/lib/
cargo run -q -p uniffi-bindgen -- generate --library "target/release/$DYLIB" \
  --language swift --out-dir .build-rust/gen
cp .build-rust/gen/omni_core.swift Sources/OmniRustCore/
cp .build-rust/gen/omni_coreFFI.h Sources/omni_coreFFI/include/
echo "Rust core ready."
