#!/bin/sh
# Fetch a specific published Vel, independent of the moving installer channels.
set -eu
cd "$(dirname "$0")/.."
release=856-85868f96e99b
case "$(uname -s)-$(uname -m)" in
  Linux-x86_64) sha=e87f7b2f76c500eb623758bec69bd24831320fef73385c5fa9e914afe20fd45a ;;
  Darwin-arm64) sha=12e0cdd9470ab30a38267103c77f0733a944ce6b4f0e207e5a3aa0ff24ffb41d ;;
  *) echo "Use tools/build-vel.sh /path/to/vel on this host." >&2; exit 1 ;;
esac
export VEL_HOME="$PWD/build/stage0"
export VEL_EXPECTED_SHA256="$sha"
sh install.sh --release "$release"
