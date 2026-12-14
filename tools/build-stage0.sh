#!/bin/sh
# Fetch a specific published Vel, independent of the moving installer channels.
set -eu
cd "$(dirname "$0")/.."
release=377-3df74c5dc70f
case "$(uname -s)-$(uname -m)" in
  Linux-x86_64) sha=f567fe4c27922b3c137ee74ea5cffd2e10be0c06ead7684634504346b82a7b84 ;;
  Darwin-arm64) sha=3847189a91e345953c8585b099e2d9fb6f763a2d70cfeedc0d1cef5477784ba2 ;;
  *) echo "Use tools/build-vel.sh /path/to/vel on this host." >&2; exit 1 ;;
esac
export VEL_HOME="$PWD/build/stage0"
export VEL_EXPECTED_SHA256="$sha"
sh install.sh --release "$release"
