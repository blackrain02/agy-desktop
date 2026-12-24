#!/usr/bin/env bash
# Build the Windows executable from WSL (no Windows Rust/Node toolchain needed).
set -euo pipefail

ROOT="$(cd "$(dirname "$0")" && pwd)"
TARGET_DIR="${CARGO_TARGET_DIR:-$HOME/.cache/agy-desktop-target}"
export CARGO_TARGET_DIR="$TARGET_DIR"

echo "==> Building frontend"
cd "$ROOT"
bun run build

echo "==> Cross-compiling Windows x64 executable (cargo-xwin)"
cd "$ROOT/src-tauri"
cargo xwin build --release --target x86_64-pc-windows-msvc

echo "==> Copying binary"
mkdir -p "$ROOT/bin"
cp "$TARGET_DIR/x86_64-pc-windows-msvc/release/agy-desktop.exe" "$ROOT/bin/agy-desktop.exe"
ls -lh "$ROOT/bin/agy-desktop.exe"
echo "Done. Run bin/agy-desktop.exe on Windows."
