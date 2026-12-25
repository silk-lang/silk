#!/bin/sh
# Run from the repository root. Use Direct to bootstrap the current LLVM emitter.
set -eu
if [ "$#" -ne 2 ]; then
  echo "usage: $0 <stage-0-silk> <stage-1-output>" >&2
  exit 2
fi

# The pinned seed cannot read contracts yet, so it gets a copy of the library without them. Contracts change
# no code. Drop this, and pass `--stdlib stdlib`, once the seed can read them.
stdlib=$2.stdlib
trap 'rm -rf "$stdlib"' EXIT
rm -rf "$stdlib"
cp -R stdlib "$stdlib"
clause='(requires|ensures|invariant|decreases)( [.][A-Za-z]+([(][^)]*[)])?)? [{]'
grep -rlE "$clause" stdlib --include='*.silk' | while read -r file; do
  awk -v clause="(^|[)}]) *$clause" '
    # Leaves out each clause up to its closing brace. The lines stay where they are.
    {
      rest = $0
      kept = ""
      while (depth > 0 || (rest !~ /^ *\/\// && match(rest, clause))) {
        if (depth == 0) {
          head = substr(rest, 1, RSTART)
          kept = kept (head ~ /[)}]$/ ? head : substr(rest, 1, RSTART - 1))
          rest = substr(rest, RSTART + RLENGTH)
          depth = 1
        }
        for (at = 1; depth > 0 && at <= length(rest); at++) {
          c = substr(rest, at, 1)
          depth += (c == "{") - (c == "}")
        }
        rest = substr(rest, at)
        if (depth > 0) { break }
      }
      print kept rest
    }' "$file" > "$2.stdlib/${file#stdlib/}"
done

"$1" --stdlib "$stdlib" --root compiler/src --no-cache \
  --backend=direct -O0 -o "$2" compiler/src/main.silk
