#!/bin/sh
# Build the seed compiler from the last release made before this repository had its current name.
# That release only reads `.vel` files, so it gets a renamed copy of the compiler sources.
# Replace this with a download of a published Silk release once there is one.
set -eu
cd "$(dirname "$0")/.."
release=861-f89417835e17
case "$(uname -s)-$(uname -m)" in
  Linux-x86_64) target=linux-x86_64 sha=c13264f1e57f9e8d754744a2e79d4b0761406b8502d0f92b4c3237e072fc5b95 ;;
  Darwin-arm64) target=macos-arm64 sha=aa7fb7706880fde17f64498d38be3ce6820608267c5d3059aec304d3823c1d57 ;;
  *) echo "Use tools/build-silk.sh /path/to/silk on this host." >&2; exit 1 ;;
esac
stage0="$PWD/build/stage0"
rm -rf "$stage0"
mkdir -p "$stage0/seed" "$stage0/bin" "$stage0/lib/silk"
ln -s ../../../../stdlib "$stage0/lib/silk/stdlib"
ln -s ../../compiler/headers "$stage0/headers"
curl -fsSL "https://releases.silklang.org/$release/vel-$target.tar.gz" -o "$stage0/seed.tar.gz"
if command -v sha256sum >/dev/null 2>&1; then
  actual=$(sha256sum "$stage0/seed.tar.gz")
else
  actual=$(shasum -a 256 "$stage0/seed.tar.gz")
fi
[ "${actual%% *}" = "$sha" ] || { echo "The seed archive has an unexpected checksum." >&2; exit 1; }
tar -xzf "$stage0/seed.tar.gz" -C "$stage0/seed"
cp -R compiler/src "$stage0/src"
find "$stage0/src" -name '*.silk' | while IFS= read -r file; do
  mv "$file" "${file%.silk}.vel"
done
VEL_NO_LLVM_DAEMON=1 "$stage0/seed/bin/vel" --root "$stage0/src" --no-cache \
  --backend=direct -O0 -o "$stage0/bin/silk" "$stage0/src/main.vel"
