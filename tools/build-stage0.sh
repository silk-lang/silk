#!/bin/sh
# Fetch a specific published Silk, independent of the moving installer channels.
set -eu
cd "$(dirname "$0")/.."
release=11660-211641b2ebcd
case "$(uname -s)-$(uname -m)" in
  Linux-x86_64) sha=83318191cfe63dd67e2b1796f3d5a710bd2fe79637010a8cae3249639673c8d9 ;;
  Darwin-arm64) sha=9e6fc77f58cb5b9cd107abe7d60c7ca3018579cbf5d81b785c75dc81b319753a ;;
  *) echo "Use tools/build-silk.sh /path/to/silk on this host." >&2; exit 1 ;;
esac
export SILK_HOME="$PWD/build/stage0"
export SILK_EXPECTED_SHA256="$sha"
sh install.sh --release "$release"
