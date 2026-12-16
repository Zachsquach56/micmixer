#!/usr/bin/env bash
set -euo pipefail
version=$1
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+-dev\.[0-9]+$ ]]
make_bundle() {
    local folder="test-$1" ext="$2" file="$3" digest="$4" script="$5"
    mkdir "$folder"
    cp "dist/$file" "$folder/candidate.$ext"
    curl -fsSL --retry 3 "https://github.com/Zachsquach56/micmixer/releases/download/v0.9.5/$file" -o "$folder/launcher.$ext"
    echo "$digest  $folder/launcher.$ext" | sha256sum -c -
    cp packaging/test/{README.txt,"$script"} "$folder/"
    cp "docs/testing/$version.md" "$folder/CHECKLIST.md"
    cp -r extension "$folder/"
    echo "$version" > "$folder/VERSION"
    (cd "$folder"; sha256sum "candidate.$ext" "launcher.$ext" VERSION > SHA256SUMS)
}
make_bundle linux AppImage MicMixer-x86_64.AppImage 86f49cce0290b6d6ab358a650af5e514d827e33ca048625920957f8310310361 start.sh
make_bundle windows exe MicMixer-Windows-x64.exe c14ab9db7a36edece1c2e8e26cfc023375ca1643f14d30adf499d2e8c4002342 start.ps1
