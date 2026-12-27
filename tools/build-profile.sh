#!/bin/sh
# Builds a compiler that counts what runs, lets it compile, and writes the profile that a release
# build can optimize for: tools/build-profile.sh <stage-1-silk> <output.profdata>
#
# Linux only. Needs clang-18, lld-18, llvm-18 and libclang-rt-18-dev (the packages of Ubuntu).
#
# It may only compile what this repository holds. Never add the sources of a benchmark that Silk is
# measured with, or programs derived from them: the compiler would then be tuned to its own test, and
# its times would say nothing about other programs. examples/bench is left out for the same reason.
#
# Make the profile from the sources that the release is built from. It loses its use within days, and
# a stale one makes the compiler larger. Two runs give slightly different profiles, because threads
# share the work differently, so keep the file to build the same release again.
set -eu
[ $# = 2 ] || { echo "usage: $0 <stage-1-silk> <output.profdata>" >&2; exit 2; }
unset CDPATH
root=$(cd "$(dirname "$0")/.." && pwd)
case $1 in /*) stage1=$1 ;; *) stage1=$PWD/$1 ;; esac
case $2 in /*) out=$2 ;; *) out=$PWD/$2 ;; esac
clang=$(command -v "${SILK_PROFILE_CLANG:-clang-18}") || { echo "clang-18 not found: install clang-18 and lld-18" >&2; exit 1; }
profdata=$(command -v llvm-profdata-18 || command -v llvm-profdata) || { echo "llvm-profdata-18 not found: install llvm-18" >&2; exit 1; }
runtime=${SILK_PROFILE_RUNTIME:-$("$clang" -print-file-name="libclang_rt.profile-$(uname -m).a")}
case $clang in /*) ;; *) clang=$PWD/$clang ;; esac
case $runtime in /*) ;; *) runtime=$PWD/$runtime ;; esac
[ -f "$runtime" ] || { echo "libclang_rt.profile not found: install libclang-rt-18-dev" >&2; exit 1; }
work=$(mktemp -d "${TMPDIR:-/tmp}/silk-profile.XXXXXX")
trap 'rm -rf "$work"' EXIT
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM
cd "$root"
export SILK_NO_LLVM_DAEMON=1 SILK_PROFILE_CLANG="$clang" SILK_HOME="$work/home" SILK_STDLIB="$root/stdlib"
unset SILK_PROFILE
silk=$work/silk
SILK_PROFILE_COUNT=$runtime "$stage1" --stdlib stdlib --root compiler/src --no-cache --cfg writeProfile \
  --backend=llvm -O2 -flto=thin --clang="$root/tools/profile-clang.sh" -Wl,--thinlto-jobs=4 -Wl,--threads=4 \
  -o "$silk" compiler/src/main.silk

# One directory of counts for each kind of work. `run` is for what has to succeed: a run that stops at
# once would count nearly as much as a good one in the end. `try` is for programs with a mistake, and for
# examples that are a part of a program or need more than this to link.
kind=
count() { LLVM_PROFILE_FILE="$work/counts/$kind/%m-%p.profraw" "$silk" "$@" > "$work/log" 2>&1; }
run() { count "$@" || { cat "$work/log" >&2; echo "training ($kind) failed: silk $*" >&2; exit 1; }; }
try() { count "$@" || :; }
started() { kind=$1; echo "$(date +%T) training: $kind"; }

started compiler
run --stdlib stdlib --backend=direct -O0 -g --no-cache --root compiler/src -o "$work/a" compiler/src/main.silk
started optimized
run --stdlib stdlib --backend=direct -O2 --no-cache --root lsp -o "$work/a" lsp/main.silk
started std
run test --stdlib stdlib --root stdlib --include-stdlib-tests --backend=direct -O0 --no-cache \
  --cache-dir "$work/test-cache" --filter NoSuchTest stdlib/tests.silk
echo "$(date +%T) training: examples"
mkdir "$work/broken"
find examples -name '*.silk' -not -path 'examples/bench/*' | sort > "$work/examples"
while read -r file; do
  dir=$(dirname "$file")
  kind=small; try --stdlib stdlib --root "$dir" --backend=direct -O0 -g --no-cache -o "$work/a" "$file"
  kind=small-optimized; try --stdlib stdlib --root "$dir" --backend=direct -O2 --no-cache -o "$work/a" "$file"
  kind=llvm; try --stdlib stdlib --root "$dir" --backend=llvm -O2 --no-cache -o "$work/a" "$file"
  # The same program, broken off after two thirds.
  head -c "$(($(wc -c < "$file") * 2 / 3))" "$file" > "$work/broken/main.silk"
  kind=errors; try --stdlib stdlib --root "$work/broken" --backend=direct -O0 --no-cache -o "$work/a" "$work/broken/main.silk"
done < "$work/examples"
started edits
cp -R lsp "$work/lsp"
n=0
for level in -O0 -O2; do
  for file in "$work"/lsp/*.silk "$work"/lsp/*.silk; do
    n=$((n + 1))
    if [ $((n % 3)) = 0 ]; then echo "fn added$n(a: i32) -> i32 { return a + $n }" >> "$file"; else echo "// $n" >> "$file"; fi
    run --stdlib stdlib --root "$work/lsp" --backend=direct $level -g --cache-dir "$work/cache" -o "$work/a" "$work/lsp/main.silk"
  done
done
started c
# The other C files of the repository need headers that `silk cc` does not have.
mkdir "$work/c"
for file in compiler/src/c/runtime/*.c compiler/src/driver/static_start/start.c tools/*/check.c; do
  for level in -O0 -O2; do
    run cc --backend=direct $level -g --no-cache -c -o "$work/a.o" "$file"
    run cc --backend=llvm $level --no-cache -c -o "$work/a.o" "$file"
  done
  cp "$file" "$work/c/$(echo "$file" | tr / _)"
done
started c-edits
for level in -O0 -O2; do
  for n in 1 2 3 4 5 6; do
    for file in "$work"/c/*.c; do
      [ $((n % 2)) = 0 ] || echo "int added_${level#-}_$n(int a) { return a + $n; }" >> "$file"
      run cc --backend=direct $level --cache-dir "$work/c-cache" -c -o "$work/a.o" "$file"
    done
  done
done

# Every kind of work counts the same, however long it ran.
most=0
for dir in "$work"/counts/*/; do
  name=$(basename "$dir")
  "$profdata" merge -o "$work/$name.profdata" "$dir"*.profraw
  total=$("$profdata" show --detailed-summary "$work/$name.profdata" | awk '/^Total count:/ { print $3 }')
  [ "${total:-0}" -gt 0 ] || { echo "no counts for $name" >&2; exit 1; }
  echo "$name $total" >> "$work/totals"
  [ "$total" -le "$most" ] || most=$total
done
set --
while read -r name total; do set -- "$@" "--weighted-input=$(((most + total / 2) / total)),$work/$name.profdata"; done < "$work/totals"
mkdir -p "$(dirname "$out")"
"$profdata" merge -o "$out" "$@"
echo "$(date +%T) wrote $out"
