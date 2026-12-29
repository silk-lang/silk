#!/bin/sh
# Lets the compiler work with the library of `tools/llvm/build.sh counting`, and keeps what was counted:
#   tools/llvm/train.sh <silk> <library> <directory>
# The directory gets `*.profraw` files, for `llvm-profdata merge` of the LLVM that built the library.
# <silk> has to be one from `tools/build-stage1.sh`: it starts and ends like any other program.
#
# As in tools/build-profile.sh, it may only compile what this repository holds, and never the sources of a
# benchmark that Silk is measured with. LLVM would then be tuned to that test.
set -eu
[ $# = 3 ] || { sed -n '2,5s/^# *//p' "$0" >&2; exit 2; }
unset CDPATH
root=$(cd "$(dirname "$0")/../.." && pwd)
silk=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
library=$(cd "$(dirname "$2")" && pwd)/$(basename "$2")
mkdir -p "$3"
out=$(cd "$3" && pwd)
work=$(mktemp -d "${TMPDIR:-/tmp}/silk-llvm.XXXXXX")
trap 'rm -rf "$work"' EXIT
cd "$root"
cat > "$work/save.c" <<'C'
#define _GNU_SOURCE
#include <dlfcn.h>
#include <stdlib.h>
#include <sys/syscall.h>
#include <unistd.h>
void _exit(int status) {
  void *library = dlopen(getenv("SILK_LIBLLVM"), RTLD_NOLOAD | RTLD_NOW);
  int (*save)(void) = library ? (int (*)(void))dlsym(library, "silk_profile_save") : 0;
  if (save) save();
  for (;;) syscall(SYS_exit_group, status);
}
C
"${CC:-cc}" -shared -fPIC -o "$work/save.so" "$work/save.c" -ldl
export SILK_LIBLLVM="$library" SILK_NO_LLVM_DAEMON=1 SILK_HOME="$work/home" LLVM_PROFILE_FILE="$out/%8m.profraw"

run() {
  name=$1; shift
  rm -rf "$work"/a "$work"/a.*
  echo "$(date +%T) training: $name"
  LD_PRELOAD="$work/save.so" "$silk" "$@" > "$work/log" 2>&1 || { cat "$work/log" >&2; echo "training ($name) failed" >&2; exit 1; }
}
mkdir "$work/objects"
for level in -O0 -O2; do
  for example in hello shapes state_machine cli_app effects pipeline json_schema drop_and_closures borrow_lifetimes allocator; do
    run "$example $level" --backend=llvm $level --no-cache --stdlib stdlib --root "examples/$example" \
      -o "$work/a" "examples/$example/main.silk"
  done
  for file in tools/kernels/kernels.c compiler/src/c/runtime/rt_decimal.c compiler/src/c/runtime/rt_int.c compiler/src/c/runtime/rt_float.c; do
    run "$file $level" cc --backend=llvm $level --no-cache -c "$file" -o "$work/a.o"
  done
  for file in rt_decimal rt_float; do
    run "$file for ARM $level" cc --backend=llvm --target=aarch64-unknown-linux-gnu $level --no-cache \
      -c "compiler/src/c/runtime/$file.c" -o "$work/a.o"
  done
  # The names of the objects tell the levels apart: `run` keeps what is in this directory.
  for part in main set grid; do
    run "training/$part.c $level" cc --backend=llvm $level --cache-dir "$work/cache" -c "tools/llvm/training/$part.c" \
      -o "$work/objects/$part$level.o"
  done
  run "link of training $level" cc --backend=llvm $level --cache-dir "$work/cache" "$work/objects/main$level.o" \
    "$work/objects/set$level.o" "$work/objects/grid$level.o" -o "$work/a"
  "$work/a" >&2
  run "WebAssembly $level" --backend=llvm --target=wasm32-unknown-unknown $level --no-cache --stdlib stdlib \
    --root examples/wasm_bridge -c --out-dir "$work/objects" examples/wasm_bridge/guest.silk
  run "standard library $level" test --backend=llvm $level --no-cache --stdlib stdlib --root stdlib \
    --include-stdlib-tests stdlib/tests.silk
  run "compiler $level" --backend=llvm $level --no-cache --stdlib stdlib --root compiler/src -o "$work/a" compiler/src/main.silk
done
# Without the library, the compiler would have used something else and nothing would have been counted.
[ "$(find "$out" -name '*.profraw' | wc -l)" -ge 2 ]
