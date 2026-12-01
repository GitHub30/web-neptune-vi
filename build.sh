#!/usr/bin/env bash
# Builds the WASM core and assembles the static site into ./dist
set -euo pipefail
cd "$(dirname "$0")"
rustup target add wasm32-unknown-unknown >/dev/null 2>&1 || true
cargo build --release --target wasm32-unknown-unknown -p galatea
rm -rf dist
mkdir -p dist
cp web/index.html web/style.css web/main.js web/shaders.js dist/
cp target/wasm32-unknown-unknown/release/galatea.wasm dist/galatea.wasm
touch dist/.nojekyll
ls -l dist
