#!/usr/bin/env bash
# Optional Silk flags select the target CPU, e.g. -march=x86-64-v3.
set -euo pipefail
src=examples/bench/x86/guard
out=${OUT:-build/native-bench}/guard
mkdir -p "$out"
"${SILK:?Set SILK to the Silk compiler executable}" --stdlib stdlib --root "$src" \
  --backend=direct -O3 --no-cache "$@" -c "$src/probe.silk" -o "$out/probe.o"
gcc -Wall -Wextra -Werror -O2 -fno-tree-vectorize -fno-strict-aliasing -no-pie \
  "$src/check.c" "$out/probe.o" -o "$out/check"
"$out/check"
