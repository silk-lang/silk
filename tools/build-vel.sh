#!/bin/sh
# Build a compiler and its companion language server using an existing Vel.
set -eu
if [ "$#" -gt 1 ]; then
  echo "usage: $0 [path-to-vel]" >&2
  exit 2
fi
vel=$(command -v "${1:-vel}") || {
  echo "Supply a Vel compiler or run tools/build-stage0.sh to rebuild the seed." >&2
  exit 1
}
case "$vel" in /*) ;; *) vel=$PWD/$vel ;; esac
cd "$(dirname "$0")/.."
mkdir -p build/release
"$vel" --no-cache --stdlib stdlib --root compiler/src --backend=llvm -O2 \
  -o build/release/vel compiler/src/main.vel
build/release/vel --no-cache --stdlib stdlib --root lsp --backend=llvm -O2 \
  -o build/release/vel-lsp lsp/main.vel
