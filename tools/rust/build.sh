#!/usr/bin/env bash
# Run inside the environment's approved build launcher.
set -euo pipefail
: "${CODEX_BUILD_DIR:?Run through the approved project build launcher}"
: "${CODEX_OUTPUT_DIR:?Missing artifact directory}"
: "${XDG_CACHE_HOME:?Missing cache directory}"
export RUSTUP_HOME="$XDG_CACHE_HOME/rustup"
export CARGO_TARGET_DIR="$CODEX_BUILD_DIR/cargo"
export CARGO_INCREMENTAL=0
# Keep build-machine paths out of distributed panic/source-location strings.
export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$(pwd)=project"$'\x1f'"--remap-path-prefix=$CARGO_HOME=dependencies"$'\x1f'"--remap-path-prefix=$CODEX_BUILD_DIR=build"
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-4}"
export CC_x86_64_pc_windows_gnu=x86_64-w64-mingw32-gcc
export AR_x86_64_pc_windows_gnu=x86_64-w64-mingw32-ar
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc
# RUSTUP_BIN can select an existing rustup executable without changing user state.
rustup_bin="${RUSTUP_BIN:-rustup}"
export RUSTC="$("$rustup_bin" which rustc --toolchain 1.95.0)"
export RUSTDOC="$("$rustup_bin" which rustdoc --toolchain 1.95.0)"
export SWC_FONT_DIR="$(python3 tools/rust/fonts.py)"
case "${1:-test}" in
  windows|verify)
    if [[ -z "${SWC_EXTRACTOR_BUNDLE:-}" ]]; then
      python3 tools/extractor/build.py
      export SWC_EXTRACTOR_BUNDLE="$CODEX_OUTPUT_DIR/extractor-windows-x64.zip"
    fi
    ;;
esac
case "${1:-test}" in
  test) "$rustup_bin" run 1.95.0 cargo test --locked --workspace ;;
  verify)
    "$rustup_bin" run 1.95.0 cargo test --locked --workspace
    "$rustup_bin" run 1.95.0 cargo build --locked --release --target x86_64-pc-windows-gnu
    cp "$CARGO_TARGET_DIR/x86_64-pc-windows-gnu/release/savage-wind-companion.exe" "$CODEX_OUTPUT_DIR/Savage Wind Companion.exe"
    ;;
  windows)
    "$rustup_bin" run 1.95.0 cargo build --locked --release --target x86_64-pc-windows-gnu
    cp "$CARGO_TARGET_DIR/x86_64-pc-windows-gnu/release/savage-wind-companion.exe" "$CODEX_OUTPUT_DIR/Savage Wind Companion.exe"
    ;;
  windows-tests)
    "$rustup_bin" run 1.95.0 cargo test --locked --workspace --target x86_64-pc-windows-gnu --no-run --message-format=json > "$CODEX_OUTPUT_DIR/windows-tests.jsonl"
    python3 tools/rust/package-tests.py
    ;;
  linux)
    "$rustup_bin" run 1.95.0 cargo build --locked --release
    cp "$CARGO_TARGET_DIR/release/savage-wind-companion" "$CODEX_OUTPUT_DIR/"
    ;;
  *) echo 'Usage: build.sh test|windows|windows-tests|linux|verify' >&2; exit 2 ;;
esac
