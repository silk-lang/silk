#!/bin/sh
# Fetch a specific published Vel, independent of the moving installer channels.
set -eu
cd "$(dirname "$0")/.."
release=359-4ffc44502c07
case "$(uname -s)-$(uname -m)" in
  Linux-x86_64) sha=80822a9a69460470f1e7ffebded47cbb069c62b38437c6a7b7d8806f57710c22 ;;
  Darwin-arm64) sha=2373abb4f51f75c0735c50c863f358616d4ff27ffe5b8908d5f8187703415534 ;;
  *) echo "Use tools/build-vel.sh /path/to/vel on this host." >&2; exit 1 ;;
esac
export VEL_HOME="$PWD/build/stage0"
export VEL_EXPECTED_SHA256="$sha"
sh install.sh --release "$release"
