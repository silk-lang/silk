#!/bin/sh
# Use the repository pin by default, or an explicit local compiler for offline builds.
set -eu
case $# in
  0) cd "$(dirname "$0")/.."
     tools/build-stage0.sh
     silk=$PWD/build/stage0/bin/silk ;;
  1) silk=$(command -v "$1") || { echo "Compiler not found: $1" >&2; exit 1; }
     case "$silk" in /*) ;; *) silk=$PWD/$silk ;; esac
     cd "$(dirname "$0")/.." ;;
  *) echo "usage: $0 [path-to-silk]" >&2; exit 2 ;;
esac
mkdir -p build/stage1 build/release
export SILK_NO_LLVM_DAEMON=1
tools/build-stage1.sh "$silk" build/stage1/silk
build/stage1/silk --no-cache --stdlib stdlib --root compiler/src --backend=llvm -O2 \
  -o build/release/silk compiler/src/main.silk
build/release/silk --no-cache --stdlib stdlib --root lsp --backend=llvm -O2 \
  -o build/release/silk-lsp lsp/main.silk
