#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/.."
config=${1:-"{}"}
product=${2:-"Arena Returns Launcher"}
image=arena-returns-launcher-build:jammy
cache="$PWD/src-tauri/target/appimage-build"
mkdir -p "$cache/home" "$cache/target"

# Keep the host's compiler flags, shared libraries, keys and .env files out of the build.
rust_version=$(awk -F '"' '/^channel = / {print $2}' rust-toolchain.toml)
docker build --platform linux/amd64 --build-arg "RUST_VERSION=$rust_version" -t "$image" - < scripts/appimage.Dockerfile
tar -cf - package.json package-lock.json index.html public src tsconfig.json svelte.config.js vite.config.ts \
  src-tauri/{Cargo.toml,Cargo.lock,build.rs,src,capabilities,icons,tauri.conf.json} |
  docker run --rm -i --platform linux/amd64 --user "$(id -u):$(id -g)" \
    --mount "type=bind,src=$cache,dst=/cache" \
    -e HOME=/cache/home -e CARGO_TARGET_DIR=/cache/target \
    "$image" bash -eu -c '
      mkdir -p /tmp/build
      cd /tmp/build
      tar -xf -
      npm ci --no-audit --no-fund
      npm run tauri build -- --config "$1" --bundles appimage -- --locked
    ' -- "$config"

version=$(node -p "require('./package.json').version")
mkdir -p dist-linux
output="dist-linux/${product// /}-$version-x86_64.AppImage"
install -m 755 "$cache/target/release/bundle/appimage/${product}_${version}_amd64.AppImage" "$output"
sha256sum "$output"
