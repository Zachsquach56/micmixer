#!/usr/bin/env bash
# Builds dist/MicMixer-x86_64.AppImage.
# Needs: rust, cargo-zigbuild + zig (for a binary that runs on glibc 2.31+ distros), libpulse-dev, appimagetool.
set -euo pipefail
cd "$(dirname "$0")/.."
APPIMAGETOOL="${APPIMAGETOOL:-appimagetool}"
TARGET=x86_64-unknown-linux-gnu
PKG_CONFIG_ALLOW_CROSS=1 RUSTFLAGS="-L /usr/lib/x86_64-linux-gnu" \
  cargo zigbuild --release --target "$TARGET.2.31"
APPDIR=$(mktemp -d)/MicMixer.AppDir
mkdir -p "$APPDIR/usr/bin" "$APPDIR/usr/share/applications" "$APPDIR/usr/share/icons/hicolor/scalable/apps"
cp "target/$TARGET/release/micmixer" "$APPDIR/usr/bin/"
cp packaging/micmixer.desktop "$APPDIR/" && cp packaging/micmixer.desktop "$APPDIR/usr/share/applications/"
cp packaging/micmixer-256.png "$APPDIR/micmixer.png"
ln -s micmixer.png "$APPDIR/.DirIcon"
cp packaging/micmixer.svg "$APPDIR/" && cp packaging/micmixer.svg "$APPDIR/usr/share/icons/hicolor/scalable/apps/"
ln -s usr/bin/micmixer "$APPDIR/AppRun"
mkdir -p dist
ARCH=x86_64 "$APPIMAGETOOL" --appimage-extract-and-run --no-appstream "$APPDIR" dist/MicMixer-x86_64.AppImage
echo "Built dist/MicMixer-x86_64.AppImage"
