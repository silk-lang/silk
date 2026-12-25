#!/bin/sh
# Rebuild `../elf_static_start.silk` from the files here. Needs Clang, LLD and llvm-objcopy.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
compile() {
  "${CLANG:-clang}" --target=x86_64-linux-gnu -O2 -fPIE -ffreestanding -fno-stack-protector \
    -fno-asynchronous-unwind-tables -ffunction-sections -fdata-sections -fno-ident -fno-addrsig \
    -Wall -Wextra -Werror -c "$here/$1.c" -o "$work/$1.o"
}
compile start
compile clib
"${CLANG:-clang}" --target=x86_64-linux-gnu -c "$here/memory.s" -o "$work/memory.o"
"${LLD:-ld.lld}" -r -o "$work/all.o" "$work/start.o" "$work/memory.o"
"${OBJCOPY:-llvm-objcopy}" --strip-unneeded "$work/all.o"
"${OBJCOPY:-llvm-objcopy}" --strip-unneeded "$work/clib.o"
# The bytes of a file as string literals of at most 112 characters. A digit after an escape has one too.
literals() {
  od -An -v -tu1 -w1 "$1" | awk '
    { c = $1 < 32 || $1 > 126 || $1 == 34 || $1 == 92 || (escaped && $1 > 47 && $1 < 56) ? sprintf("\\%o", $1) : sprintf("%c", $1)
      escaped = length(c) > 1
      if (length(line c) > 112) { print "  \"" line "\""; line = "" }
      line = line c }
    END { print "  \"" line "\"" }'
}
hash() { (cd "$here" && cat "$@") | sha256sum | cut -d' ' -f1; }
{
  cat <<'END'
// Start-up code for Linux executables that do not need libc (`driver.elf_static_start`).
// Generated from `static_start/` by `static_start/build.sh`. Do not edit.

END
  printf '/// SHA-256 of `start.c`, `memory.s`, `clib.c` and `errors.h` in this order.\n'
  printf 'pub const SOURCE_HASH: str = "%s"\n\n' "$(hash start.c memory.s clib.c errors.h)"
  printf '/// The relocatable object file. Each function has a section of its own.\npub const OBJECT: str =\n'
  literals "$work/all.o"
  printf '\n/// What programs from `silk cc` can use on top of [`OBJECT`].\npub const C_LIBRARY: str =\n'
  literals "$work/clib.o"
} > "$here/../elf_static_start.silk"
