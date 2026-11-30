#!/usr/bin/env bash
# The verified LLVM release for local development and CI on Linux and macOS, reduced to the tools
# the compiler and its checks run. A full release is about 12 GB unpacked; this keeps about 1 GB,
# so a CI cache restores in seconds. Windows uses scripts/setup-windows-llvm.ps1.
# usage: scripts/setup-llvm.sh [destination]   (default .scratch/llvm-22.1.8)
set -euo pipefail

case "$(uname -s)/$(uname -m)" in
  Linux/x86_64)
    asset=Linux-X64
    digest=df0e1ecf16caf3489a272a5eea4eec9b0d82878f6477fa309504f918a0006384
    ;;
  Linux/aarch64 | Linux/arm64)
    asset=Linux-ARM64
    digest=805efad2bb91cb4967fa569e0881d10c0f69c04461cf671cccbae19f547acc34
    ;;
  Darwin/arm64)
    asset=macOS-ARM64
    digest=f260f4f7c0d430828a81ae8a3826a1d63fc0963ec2459489308cc23b1f7eab4f
    ;;
  *)
    echo "No verified LLVM release for $(uname -s)/$(uname -m)" >&2
    exit 1
    ;;
esac

# Every tool a build, link, or check names: Clang and its resource directory; lld under each of
# its linker names; the archivers, the resource compiler and the bitcode linker the toolchain
# runs (stdlib/silk/build/toolchain.silk); llvm-profdata for profile-guided release builds; and
# the inspectors the compiler's checks read objects and IR with.
tools=(
  clang clang-22 lld ld.lld ld64.lld wasm-ld lld-link
  llvm-ar llvm-dlltool llvm-lib llvm-ranlib llvm-rc llvm-link llvm-profdata
  llvm-readobj llvm-readelf llvm-nm llvm-objdump llvm-objcopy llvm-strip llvm-size
  llvm-dwarfdump llvm-symbolizer llvm-dis llvm-as llvm-mc opt
)

destination=${1:-.scratch/llvm-22.1.8}
if [ ! -x "$destination/bin/clang" ]; then
  mkdir -p "$(dirname "$destination")"
  temporary=$(mktemp -d "$(dirname "$destination")/.llvm-download.XXXXXX")
  trap 'rm -rf "$temporary"' EXIT
  curl --fail --location --retry 5 --retry-all-errors --retry-delay 5 \
    "https://github.com/llvm/llvm-project/releases/download/llvmorg-22.1.8/LLVM-22.1.8-$asset.tar.xz" \
    -o "$temporary/llvm.tar.xz"
  if command -v sha256sum > /dev/null; then
    echo "$digest  $temporary/llvm.tar.xz" | sha256sum -c -
  else
    echo "$digest  $temporary/llvm.tar.xz" | shasum -a 256 -c -
  fi
  top="LLVM-22.1.8-$asset"
  members=("$top/lib/clang")
  for tool in "${tools[@]}"; do members+=("$top/bin/$tool"); done
  mkdir "$temporary/install"
  tar -xf "$temporary/llvm.tar.xz" --strip-components=1 -C "$temporary/install" "${members[@]}"
  for tool in "${tools[@]}"; do
    test -x "$temporary/install/bin/$tool" || { echo "The LLVM release has no bin/$tool" >&2; exit 1; }
  done
  # A failed download or extraction never publishes a partial installation.
  rm -rf "$destination"
  mv "$temporary/install" "$destination"
fi
"$destination/bin/clang" --version
