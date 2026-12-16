#!/bin/sh
# Run from the repository root. The pinned compiler can miscompile packed
# operator tags through LLVM. Use Direct to bootstrap the current LLVM emitter.
set -eu
if [ "$#" -ne 2 ]; then
  echo "usage: $0 <stage-0-vel> <stage-1-output>" >&2
  exit 2
fi
exec "$1" --stdlib stdlib --root compiler/src --no-cache \
  --backend=direct -O0 -o "$2" compiler/src/main.vel
