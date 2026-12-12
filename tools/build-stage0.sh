#!/bin/sh
# Rebuild the pinned seed compiler from the pre-cutover history.
set -eu
cd "$(dirname "$0")/.."
seed=e148fe6d4e8776acb542f77276aba8e434e062f1
if ! git cat-file -e "$seed^{commit}" 2>/dev/null; then
  echo "Missing seed $seed. Use a full clone or supply a working vel binary." >&2
  exit 1
fi
mkdir -p build
dir=$(mktemp -d "$PWD/build/seed.XXXXXXXX")
git archive -o "$dir/seed.tar" "$seed" silk.toml compiler
tar -xf "$dir/seed.tar" -C "$dir"
(cd "$dir/compiler" && silk build --release)
set -- "$dir"/build/*/release/vel
if [ "$#" -ne 1 ] || [ ! -x "$1" ]; then
  echo "Unable to locate the host compiler under $dir/build" >&2
  exit 1
fi
cp "$1" build/vel0
echo "Seed ready at $PWD/build/vel0"
