#!/bin/sh
# Build the same source three times, bypassing module caches and any live LLVM daemon.
set -eu

if [ "$#" -lt 1 ] || [ "$#" -gt 2 ]; then
  echo "usage: $0 <stage-0-silk> [direct|llvm|both]" >&2
  exit 2
fi
stage0=$(command -v "$1") || { echo "Cannot find $1" >&2; exit 2; }
case "$stage0" in /*) ;; *) stage0=$PWD/$stage0 ;; esac
case "${2:-both}" in
  both) backends="direct llvm" ;;
  direct|llvm) backends=$2 ;;
  *) echo "Expected direct, llvm or both" >&2; exit 2 ;;
esac

cd "$(dirname "$0")/.."
src=$PWD/compiler/src
mkdir -p build/bootstrap
out=$(mktemp -d "$PWD/build/bootstrap/run.XXXXXXXX")
echo "Bootstrap directory $out"
export SILK_NO_LLVM_DAEMON=1
if command -v sha256sum >/dev/null; then
  digest() { sha256sum "$@"; }
else
  digest() { shasum -a 256 "$@"; }
fi
echo "Building direct silk1 with $stage0"
tools/build-stage1.sh "$stage0" "$out/silk1"
for backend in $backends; do
  case "$backend" in direct) opt=-O0 ;; llvm) opt=-O2 ;; esac
  dir=$out/$backend
  mkdir "$dir"
  previous=$out/silk1
  for stage in 2 3; do
    echo "Building $backend silk$stage with $previous"
    "$previous" --stdlib "$PWD/stdlib" --root "$src" --no-cache \
      --backend="$backend" "$opt" -o "$dir/silk$stage" "$src/main.silk"
    previous=$dir/silk$stage
  done
  digest "$dir/silk2" "$dir/silk3"
  cmp "$dir/silk2" "$dir/silk3"
  echo "$backend fixed point verified"
done
