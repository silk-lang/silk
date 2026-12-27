#!/bin/sh
# Stands in for Clang (`silk --clang=tools/profile-clang.sh`) in a ThinLTO build of the compiler, and
# passes on what a build with a profile needs and Silk has no options for:
#   SILK_PROFILE_COUNT=<libclang_rt.profile-*.a>  build a compiler that counts what runs
#   SILK_PROFILE=<file.profdata>                  optimize for what such a compiler has counted
# SILK_PROFILE_CLANG is the real Clang, or else clang-18.
set -eu
clang=${SILK_PROFILE_CLANG:-clang-18}
if [ "${1:-}" = -cc1 ]; then
  # The profile names a private function by its file. With the directories it would only fit builds in the
  # same checkout.
  [ -z "${SILK_PROFILE_COUNT:-}${SILK_PROFILE:-}" ] || set -- "$@" -mllvm -static-func-full-module-prefix=false
  if [ -n "${SILK_PROFILE_COUNT:-}" ]; then exec "$clang" "$@" -fprofile-instrument=llvm -fprofile-update=atomic; fi
  if [ -n "${SILK_PROFILE:-}" ]; then exec "$clang" "$@" "-fprofile-instrument-use-path=$SILK_PROFILE"; fi
elif [ -n "${SILK_PROFILE_COUNT:-}" ]; then
  # The calls into the library only appear while the linker optimizes, when it no longer looks for them.
  exec "$clang" "$@" -Wl,--whole-archive "$SILK_PROFILE_COUNT" -Wl,--no-whole-archive
fi
exec "$clang" "$@"
