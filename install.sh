#!/bin/sh
set -eu

fail() {
  printf 'silk: %s\n' "$*" >&2
  exit 1
}

channel=pinned
case "$#:${1-}" in
  0:) ;;
  1:--latest) channel=latest ;;
  2:--version) channel=version; version=$2 ;;
  2:--release) channel=explicit; id=$2 ;;
  *) fail 'usage: sh install.sh [--latest | --release COUNT-HASH | --version VERSION]' ;;
esac

case "$(uname -s)-$(uname -m)" in
  Linux-x86_64) target=linux-x86_64 ;;
  Darwin-arm64) target=macos-arm64 ;;
  *) fail 'supported platforms are Linux x86_64 and macOS arm64' ;;
esac

base=${SILK_RELEASES:-https://releases.silklang.org}
home=${SILK_HOME:-"$HOME/.silk"}
mkdir -p "$home/bin" "$home/versions"
tmp=$(mktemp -d "$home/.install.XXXXXXXX")
trap 'rm -rf "$tmp"' EXIT
trap 'exit 1' HUP INT TERM
curl -fsSL "$base/releases.json" -o "$tmp/manifest"

# The publisher writes each channel on its own line and compact target hashes.
if [ "$channel" = version ]; then
  case "$version" in
    ''|*[!0-9a-zA-Z.+-]*) fail 'expected a complete version' ;;
  esac
  id=$(awk -F'"' -v version="$version" '/^  "versions":/ { for (i=4;i<=NF;i+=4) if ($i==version) print $(i+2) }' "$tmp/manifest")
  [ -n "$id" ] || fail "No release for $version"
elif [ "$channel" != explicit ]; then
  id=$(sed -n "s/^  \"$channel\": \"\([^\"]*\)\",$/\1/p" "$tmp/manifest")
  [ -n "$id" ] || fail "No $channel release yet. Try --latest or --release COUNT-HASH."
fi
case "$id" in
  ''|*[!0-9a-f-]*) fail 'expected a release ID like 71-5a7d9716fc79' ;;
esac
hash=$(sed -n "s/.*\"$id\":{[^}]*\"$target\":\"\([0-9a-f]*\)\".*/\1/p" "$tmp/manifest")
[ "${#hash}" = 64 ] || fail "Unknown release $id for $target"
[ "$hash" = "${SILK_EXPECTED_SHA256:-$hash}" ] || fail "Unexpected archive hash for $id"

dir="$home/versions/$id"
if [ ! -x "$dir/bin/silk" ]; then
  curl -fsSL "$base/$id/silk-$target.tar.gz" -o "$tmp/silk.tar.gz"
  if command -v sha256sum >/dev/null 2>&1; then
    actual=$(sha256sum "$tmp/silk.tar.gz")
  else
    actual=$(shasum -a 256 "$tmp/silk.tar.gz")
  fi
  [ "${actual%% *}" = "$hash" ] || fail 'archive checksum mismatch'
  mkdir "$tmp/toolchain"
  tar -xzf "$tmp/silk.tar.gz" -C "$tmp/toolchain"
  [ -x "$tmp/toolchain/bin/silk" ] || fail 'missing compiler in archive'
  mv "$tmp/toolchain" "$dir"
fi
if [ "$channel" = version ]; then
  [ "$("$dir/bin/silk" --version)" = "silk $version" ] || fail 'installed compiler version mismatch'
fi
ln -sfn "../versions/$id/bin/silk" "$home/bin/silk"
# Builds work without this, and only the first ones in each project take longer.
SILK_HOME="$home" "$dir/bin/silk" warm >/dev/null 2>&1 || true
printf 'Installed Silk %s in %s/bin\n' "$id" "$home"
case ":$PATH:" in
  *":$home/bin:"*) ;;
  *) printf "export PATH=\"%s/bin:\$PATH\"\n" "$home" ;;
esac
