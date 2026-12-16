#!/usr/bin/env bash
set -euo pipefail
version=$1
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+-dev\.[0-9]+$ ]]
base=$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)
next=${version%-dev.*}
[[ "$next" != "$base" && "$(printf '%s\n' "$base" "$next" | sort -V | tail -1)" == "$next" ]]
sed -i "s/^version = \"$base\"$/version = \"$version\"/" Cargo.toml
sed -i "/^name = \"micmixer\"$/ {n;s/.*/version = \"$version\"/;}" Cargo.lock
