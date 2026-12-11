#!/bin/sh
set -eu

fail() {
  printf 'vel: %s\n' "$*" >&2
  exit 1
}

channel=pinned
case "$#:${1-}" in
  0:) ;;
  1:--latest) channel=latest ;;
  2:--release) channel=explicit; id=$2 ;;
  *) fail 'usage: sh install.sh [--latest | --release COUNT-HASH]' ;;
esac

case "$(uname -s)-$(uname -m)" in
  Linux-x86_64) target=linux-x86_64 ;;
  Darwin-arm64) target=macos-arm64 ;;
  *) fail 'supported platforms are Linux x86_64 and macOS arm64' ;;
esac

base=${VEL_RELEASES:-https://pub-d860982475ee49c4a2d890d2ac0920d8.r2.dev}
home=${VEL_HOME:-"$HOME/.vel"}
mkdir -p "$home/bin" "$home/versions"
tmp=$(mktemp -d "$home/.install.XXXXXXXX")
trap 'rm -rf "$tmp"' EXIT
trap 'exit 1' HUP INT TERM
curl -fsSL "$base/releases.json" -o "$tmp/manifest"

# The publisher writes each channel on its own line and compact target hashes.
if [ "$channel" != explicit ]; then
  id=$(sed -n "s/^  \"$channel\": \"\([^\"]*\)\",$/\1/p" "$tmp/manifest")
  [ -n "$id" ] || fail "No $channel release yet. Try --latest or --release COUNT-HASH."
fi
case "$id" in
  ''|*[!0-9a-f-]*) fail 'expected a release ID like 71-5a7d9716fc79' ;;
esac
hash=$(sed -n "s/.*\"$id\":{[^}]*\"$target\":\"\([0-9a-f]*\)\".*/\1/p" "$tmp/manifest")
[ "${#hash}" = 64 ] || fail "Unknown release $id for $target"
[ "$hash" = "${VEL_EXPECTED_SHA256:-$hash}" ] || fail "Unexpected archive hash for $id"

dir="$home/versions/$id"
if [ ! -x "$dir/bin/vel" ]; then
  curl -fsSL "$base/$id/vel-$target.tar.gz" -o "$tmp/vel.tar.gz"
  if command -v sha256sum >/dev/null 2>&1; then
    actual=$(sha256sum "$tmp/vel.tar.gz")
  else
    actual=$(shasum -a 256 "$tmp/vel.tar.gz")
  fi
  [ "${actual%% *}" = "$hash" ] || fail 'archive checksum mismatch'
  mkdir "$tmp/toolchain"
  tar -xzf "$tmp/vel.tar.gz" -C "$tmp/toolchain"
  [ -x "$tmp/toolchain/bin/vel" ] || fail 'missing compiler in archive'
  mv "$tmp/toolchain" "$dir"
fi
ln -sfn "../versions/$id/bin/vel" "$home/bin/vel"
printf 'Installed Vel %s in %s/bin\n' "$id" "$home"
case ":$PATH:" in
  *":$home/bin:"*) ;;
  *) printf "export PATH=\"%s/bin:\$PATH\"\n" "$home" ;;
esac
