#!/bin/sh
# Use the repository pin by default, or an explicit local compiler for offline builds.
# SILK_PROFILE names a profile of tools/build-profile.sh to optimize the compiler for. That takes
# clang-18 and lld-18 and builds as the Linux releases are built, with ThinLTO.
set -eu
if [ -n "${SILK_PROFILE:-}" ]; then
  unset CDPATH
  [ -f "$SILK_PROFILE" ] || { echo "Profile not found: $SILK_PROFILE" >&2; exit 1; }
  export SILK_PROFILE="$(cd "$(dirname "$SILK_PROFILE")" && pwd)/$(basename "$SILK_PROFILE")"
fi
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
set --
[ -z "${SILK_PROFILE:-}" ] || set -- -flto=thin --clang="$PWD/tools/profile-clang.sh" -Wl,--thinlto-jobs=4 -Wl,--threads=4
# Saves most of the time to start the compiler (`static_start/compiler.c`).
if [ "$(uname -sm)" = "Linux x86_64" ]; then
  clang=$(command -v clang-18 || command -v clang || true)
  [ -z "$clang" ] || set -- "$@" $(CLANG="$clang" compiler/src/driver/static_start/build-compiler.sh build/own-start)
fi
build/stage1/silk --no-cache --stdlib stdlib --root compiler/src --backend=llvm -O2 "$@" \
  -o build/release/silk compiler/src/main.silk
build/release/silk --no-cache --stdlib stdlib --root lsp --backend=llvm -O2 \
  -o build/release/silk-lsp lsp/main.silk

mkdir -p build/release/silk-tools
cp tools/silk-tools/*.py build/release/silk-tools/
# Match the installed layout for sandboxed compiler invocations.
mkdir -p build/lib/silk
if [ ! -e build/lib/silk/stdlib ]; then
  ln -s ../../../stdlib build/lib/silk/stdlib
fi
