#!/bin/sh
# Run from the repository root. Use Direct to bootstrap the current LLVM emitter.
set -eu
if [ "$#" -ne 2 ]; then
  echo "usage: $0 <stage-0-silk> <stage-1-output>" >&2
  exit 2
fi

# The pinned seed cannot read contracts yet, so it gets a copy of the library without them. Contracts change
# no code. Each must stand on one line and hold no inner braces. Drop this, and pass `--stdlib stdlib`, once
# the seed can read them.
stdlib=$2.stdlib
trap 'rm -rf "$stdlib"' EXIT
rm -rf "$stdlib"
cp -R stdlib "$stdlib"
clause='(requires|ensures|invariant|decreases)( [.][A-Za-z]+([(][^)]*[)])?)? [{][^{}]*[}]'
grep -rlE "$clause" stdlib --include='*.silk' | while read -r file; do
  sed -E -e ':a' -e "s/(^|[)}]) *$clause/\\1/" -e ta "$file" > "$stdlib/${file#stdlib/}"
done

"$1" --stdlib "$stdlib" --root compiler/src --no-cache \
  --backend=direct -O0 -o "$2" compiler/src/main.silk
