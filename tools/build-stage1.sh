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
# The seed also predates outlives bounds on generic impls and treats enum
# variants as module names. Adapt the unused codecs and conflicting constants
# in the seed copy only. The new compiler reads the original library.
codec="$copy/stdlib/schema/codec.silk"
sed -E "/^impl<'a, /{ s/^impl<'a, /impl</; s/: 'a//g; }" "$codec" > "$copy/stripped"
mv "$copy/stripped" "$codec"

schema="$copy/stdlib/schema/mod.silk"
sed -E "s/^pub const (Any|String|Int|Boolean):/pub const Field\\1:/" "$schema" > "$copy/stripped"
mv "$copy/stripped" "$schema"

clause='(requires|ensures|invariant|decreases)( [.][A-Za-z]+([(][^)]*[)])?)? [{][^{}]*[}]'
grep -rlE "$clause" "$copy" --include='*.silk' | while read -r file; do
  sed -E -e ':a' -e "s/^([^\"]*[)}])? *$clause/\\1/" -e ta "$file" > "$copy/stripped"
  mv "$copy/stripped" "$file"
done

"$1" --stdlib "$copy/stdlib" --root "$copy/src" --no-cache \
  --backend=direct -O0 -o "$2" "$copy/src/main.silk"

# Build the package supervisor with the new compiler, never the seed.
# Keep TLS in the companion, outside the compiler and its isolated builds.
out=$2
case "$(uname -s)-$(uname -m)" in
  Linux-x86_64)
    lib=/usr/lib/x86_64-linux-gnu
    if [ -f "$lib/libcrypto.a" ]; then
      set -- "$lib/libcrypto.a"
      for codec in z zstd; do
        if [ -f "$lib/lib$codec.a" ]; then set -- "$@" "$lib/lib$codec.a"; fi
      done
    else
      set -- -lcrypto
    fi ;;
  Darwin-arm64)
    set -- "${SILK_OPENSSL_LIB:-/opt/homebrew/opt/openssl@3/lib}/libcrypto.a" -lz ;;
  *) set -- -lcrypto ;;
esac
"$out" --stdlib stdlib --root compiler/src --no-cache --backend=direct -O2 \
  -o "$out-pkg" compiler/src/pkg/main.silk "$@"
