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

# The binary seed requires terminators. Build the last dual-syntax revision
# from its own sources before compiling the current tree. A shallow checkout
# (including the release workflow) may need the pinned commit from origin.
bridge=2d7eea657364a644f95453eb3546b0e4b3a9e340
if ! git cat-file -e "$bridge^{commit}" 2>/dev/null; then
  git fetch --no-tags --depth=1 origin "$bridge"
fi
src="$PWD/build/bridge-$bridge"
mkdir -p "$src"
git archive "$bridge" compiler/src stdlib | tar -xf - -C "$src"
(
  cd "$src"
  "$VEL_HOME/versions/$release/bin/vel" --stdlib stdlib --root compiler/src \
    --no-cache --backend=direct -O0 -o "$VEL_HOME/bin/bridge" compiler/src/main.vel
)
mv -f "$VEL_HOME/bin/bridge" "$VEL_HOME/bin/vel"
