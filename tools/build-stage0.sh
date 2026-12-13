#!/bin/sh
# Fetch a specific published Vel, independent of the moving installer channels.
set -eu
cd "$(dirname "$0")/.."
release=363-ba2173bbed90
case "$(uname -s)-$(uname -m)" in
  Linux-x86_64) sha=f2e1aea8ad8ce61e1eb642b9c46b0eba30576abbd54998d678222eac6b8e0cc0 ;;
  Darwin-arm64) sha=547472daafaacef8c735bf4d7f01dda2baf4a3daf4cdaf1ed7f9e4f7cc1a290e ;;
  *) echo "Use tools/build-vel.sh /path/to/vel on this host." >&2; exit 1 ;;
esac
export VEL_HOME="$PWD/build/stage0"
export VEL_EXPECTED_SHA256="$sha"
sh install.sh --release "$release"
