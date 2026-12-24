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

# The binary seed does not know `var`. Build the last revision that reads both
# syntaxes from its own sources before compiling the current tree. A shallow
# checkout (including the release workflow) may need that commit from origin.
bridge=8514970dd146bc41d6c89fc024c28bede5c13977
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
