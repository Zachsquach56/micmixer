#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
sha256sum -c SHA256SUMS
export XDG_CONFIG_HOME="$PWD/test-profile"
export XDG_DATA_HOME="$PWD/test-profile/data"
dev="$XDG_CONFIG_HOME/micmixer/developer"
version=$(cat VERSION)
mkdir -p "$dev"
if [[ ! -e "$dev/initialized" ]]; then
    cp candidate.AppImage "$dev/MicMixer-$version.AppImage"
    chmod +x "$dev/MicMixer-$version.AppImage"
    printf '%s sha256:%s' "$version" "$(sha256sum candidate.AppImage | cut -d' ' -f1)" > "$dev/active"
    touch "$dev/enabled" "$dev/initialized"
fi
chmod +x launcher.AppImage
exec ./launcher.AppImage
