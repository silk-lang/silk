#!/bin/sh
# Fetch a specific published Vel, independent of the moving installer channels.
set -eu
cd "$(dirname "$0")/.."
release=746-17da0d324bc9
case "$(uname -s)-$(uname -m)" in
  Linux-x86_64) sha=8d0128e227c1be8af21a524c8a45a25c9b3875348093992566cf032ae271bc4c ;;
  Darwin-arm64) sha=a0366f952db71504f6af4f6f11e9373b27d7b3365d9b8d759260f8961739f472 ;;
  *) echo "Use tools/build-vel.sh /path/to/vel on this host." >&2; exit 1 ;;
esac
export VEL_HOME="$PWD/build/stage0"
export VEL_EXPECTED_SHA256="$sha"
sh install.sh --release "$release"
