#!/bin/sh
# Fetch a specific published Vel, independent of the moving installer channels.
set -eu
cd "$(dirname "$0")/.."
release=381-96ec75f2fd40
case "$(uname -s)-$(uname -m)" in
  Linux-x86_64) sha=9b60e8ef220f4dd67d6ff2e85e5663d7e0b8c3d7719a636a3aea9ebd9ef8902f ;;
  Darwin-arm64) sha=eb9e28133635974e0b728894b1f58e5af32da215bf22ec3d04b0cd4012984b4a ;;
  *) echo "Use tools/build-vel.sh /path/to/vel on this host." >&2; exit 1 ;;
esac
export VEL_HOME="$PWD/build/stage0"
export VEL_EXPECTED_SHA256="$sha"
sh install.sh --release "$release"
