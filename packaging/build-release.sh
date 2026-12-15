#!/usr/bin/env bash
# Builds every download into dist/:
#   MicMixer-x86_64.AppImage, MicMixer-Windows-x64.exe, MicMixer-Tab-Control-extension.zip
# Used by .github/workflows/release.yml; also works locally on Ubuntu/Mint/Debian.
# Needs: rust (+ x86_64-pc-windows-gnu target), libpulse-dev, mingw-w64, zip,
#        cargo-zigbuild + zig, appimagetool (set APPIMAGETOOL to its path).
set -euo pipefail
cd "$(dirname "$0")/.."

# Linux AppImage (binary built against glibc 2.31 so it runs on older distros too).
packaging/build-appimage.sh

# Windows .exe (cross-compiled with mingw-w64).
cargo build --release --target x86_64-pc-windows-gnu
cp target/x86_64-pc-windows-gnu/release/micmixer.exe dist/MicMixer-Windows-x64.exe

# Browser extension.
tmp=$(mktemp -d)
cp -r extension "$tmp/MicMixer-Tab-Control"
rm -f dist/MicMixer-Tab-Control-extension.zip
(cd "$tmp" && zip -qr - MicMixer-Tab-Control) > dist/MicMixer-Tab-Control-extension.zip
rm -rf "$tmp"

ls -la dist
