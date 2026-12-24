#!/usr/bin/env bash
# Run from the repository root with SILK set to the compiler to benchmark.
set -euo pipefail
out=${OUT:-build/native-bench}
compiler=${SILK:?Set SILK to the Silk compiler executable}
key=${1:-direct}
if (( $# )); then shift; fi
if (( ! $# )); then set -- streams mixed transfer library workloads holdout suite bench; fi
flags=(--backend=direct)
case "$key" in
  llvm) flags=(--backend=llvm) ;;
  full) flags=(--backend=llvm -flto=full) ;;
esac
mkdir -p "$out/bin"
python3 examples/bench/x86/prepare.py "$out/src"
for suite in "$@"; do
  root="$out/src/$suite"
  if [[ $suite == suite ]]; then root=examples/bench/x86/suite; fi
  if [[ $suite == bench ]]; then root=examples/bench; fi
  dest="$out/bin/$key-$suite"
  "$compiler" --stdlib stdlib --root "$root" "${flags[@]}" -O3 --no-cache -j 3 -o "$dest" "$root/main.silk"
done
