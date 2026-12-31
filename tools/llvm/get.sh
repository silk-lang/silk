#!/bin/sh
# Downloads the library that .github/workflows/llvm.yml built for this version: tools/llvm/get.sh <directory>
set -eu
[ $# = 1 ] || { echo "usage: $0 <directory>" >&2; exit 2; }
here=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$1"
cd "$1"
tag=llvm-$(cat "$here/version")
curl -fsSL --retry 3 -o llvm.tar.xz "https://github.com/silk-lang/silk/releases/download/$tag/$tag-linux-x86_64.tar.xz"
echo "$(cat "$here/sha256")  llvm.tar.xz" | sha256sum -c - >&2
tar -xJf llvm.tar.xz --no-same-owner
rm llvm.tar.xz
