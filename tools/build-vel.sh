#!/bin/sh
# Use the repository pin by default, or an explicit local compiler for offline builds.
set -eu
case $# in
  0) cd "$(dirname "$0")/.."
     tools/build-stage0.sh
     vel=$PWD/build/stage0/bin/vel ;;
  1) vel=$(command -v "$1") || { echo "Compiler not found: $1" >&2; exit 1; }
     case "$vel" in /*) ;; *) vel=$PWD/$vel ;; esac
     cd "$(dirname "$0")/.." ;;
  *) echo "usage: $0 [path-to-vel]" >&2; exit 2 ;;
esac
mkdir -p build/stage1 build/release
export VEL_NO_LLVM_DAEMON=1
tools/build-stage1.sh "$vel" build/stage1/vel
build/stage1/vel --no-cache --stdlib stdlib --root compiler/src --backend=llvm -O2 \
  -o build/release/vel compiler/src/main.vel
build/release/vel --no-cache --stdlib stdlib --root lsp --backend=llvm -O2 \
  -o build/release/vel-lsp lsp/main.vel
