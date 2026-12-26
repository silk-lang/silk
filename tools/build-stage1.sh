#!/bin/sh
# Run from the repository root. Use Direct to bootstrap the current LLVM emitter.
set -eu
if [ "$#" -ne 2 ]; then
  echo "usage: $0 <stage-0-silk> <stage-1-output>" >&2
  exit 2
fi

# The pinned seed cannot read contracts yet, so it gets a copy of the sources without them. Contracts change
# no code. Each must stand on one line, hold no inner braces and have no string in front of it: the text of a
# string stays as it is. Drop this, and pass the sources themselves, once the seed can read them.
copy=$2.sources
trap 'rm -rf "$copy"' EXIT
rm -rf "$copy"
mkdir -p "$copy"
cp -R stdlib compiler/src "$copy"
clause='(requires|ensures|invariant|decreases)( [.][A-Za-z]+([(][^)]*[)])?)? [{][^{}]*[}]'
grep -rlE "$clause" "$copy" --include='*.silk' | while read -r file; do
  sed -E -e ':a' -e "s/^([^\"]*[)}])? *$clause/\\1/" -e ta "$file" > "$copy/stripped"
  mv "$copy/stripped" "$file"
done

"$1" --stdlib "$copy/stdlib" --root "$copy/src" --no-cache \
  --backend=direct -O0 -o "$2" "$copy/src/main.silk"
