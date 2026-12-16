#!/usr/bin/env bash
# Builds every download into dist/:
#   MicMixer-x86_64.AppImage, MicMixer-Setup.exe (Windows installer), MicMixer-Windows-x64.exe
#   (portable; also what installed copies update from), MicMixer-Tab-Control-extension.zip
# Used by .github/workflows/release.yml; also works locally on Ubuntu/Mint/Debian.
# Needs: rust (+ x86_64-pc-windows-gnu target), libpulse-dev, mingw-w64, nsis, zip,
#        cargo-zigbuild + zig, appimagetool (set APPIMAGETOOL to its path).
set -euo pipefail
cd "$(dirname "$0")/.."

# Linux AppImage (binary built against glibc 2.31 so it runs on older distros too).
packaging/build-appimage.sh

# Windows .exe (cross-compiled with mingw-w64).
cargo build --release --target x86_64-pc-windows-gnu
cp target/x86_64-pc-windows-gnu/release/micmixer.exe dist/MicMixer-Windows-x64.exe

# Windows setup wizard (NSIS), wrapping the .exe above.
version=$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)
if [[ "$version" == *-dev.* ]]; then exit 0; fi
makensis -V2 -DVERSION="$version" -DROOT="$PWD" packaging/windows/installer.nsi

# Browser extension.
tmp=$(mktemp -d)
cp -r extension "$tmp/MicMixer-Tab-Control"
rm -f dist/MicMixer-Tab-Control-extension.zip
(cd "$tmp" && zip -qr - MicMixer-Tab-Control) > dist/MicMixer-Tab-Control-extension.zip
rm -rf "$tmp"

ls -la dist
