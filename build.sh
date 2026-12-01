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
# screenshots used by the README and articles
cp -r web/img dist/img
# Cache-busting: the page, scripts and wasm share one binary contract, so they must be fetched as a set.
v=$(cat dist/main.js dist/shaders.js dist/style.css dist/galatea.wasm | sha256sum | cut -c1-12)
sed -i "s|src=\"main.js\"|src=\"main.js?v=$v\"|; s|href=\"style.css\"|href=\"style.css?v=$v\"|" dist/index.html
sed -i "s|'./shaders.js'|'./shaders.js?v=$v'|; s|'./galatea.wasm'|'./galatea.wasm?v=$v'|" dist/main.js
grep -q "main.js?v=$v" dist/index.html && grep -q "galatea.wasm?v=$v" dist/main.js && grep -q "shaders.js?v=$v" dist/main.js
touch dist/.nojekyll
ls -l dist
