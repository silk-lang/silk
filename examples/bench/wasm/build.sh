#!/usr/bin/env bash
# Run at the repository root. Use the self-hosted Silk compiler.
set -euo pipefail
out=${1:?provide an output directory}
compiler=${SILK:-silk}
mkdir -p "$out"/{direct,scalar,llvm,full}
# Isolate LLVM objects from all previous builds.
objects=$(mktemp -d "$out/objects.XXXXXXXX")
for suite in workloads holdout library transfer mixed streams; do
  root=examples/bench/wasm/$suite
  common=(--stdlib stdlib --root "$root" --target wasm32-unknown-unknown -O3 --no-cache)
  "$compiler" "${common[@]}" --backend=direct -o "$out/direct/$suite.wasm" "$root/main.silk"
  "$compiler" "${common[@]}" --backend=direct -mno-simd128 -o "$out/scalar/$suite.wasm" "$root/main.silk"
  for variant in llvm full; do
    flags=()
    if [[ $variant == full ]]; then flags=(-flto=full); fi
    path="$objects/$suite-$variant.wasm"
    "$compiler" "${common[@]}" --backend=llvm "${flags[@]}" -o "$path" "$root/main.silk"
    # The default LLVM executable exports main. Also export the timed entry.
    wasm-ld --no-entry --export=main --export=run "$path.units/"*.o -o "$out/$variant/$suite.wasm"
  done
done
