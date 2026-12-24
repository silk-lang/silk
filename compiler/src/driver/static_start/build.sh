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
hash() { (cd "$here" && cat "$@") | sha256sum | cut -d' ' -f1; }
{
  cat <<'END'
// Start-up code for Linux executables that do not need libc (`driver.elf_static_start`).
// Generated from `static_start/` by `static_start/build.sh`. Do not edit.
import std.collections.bytes { ByteBuf }
import std.encoding.base64 as base64
import std.mem.allocator { AllocRef }
import std.mem.layout { AllocError }

END
  printf '/// SHA-256 of `start.c`, `memory.s`, `clib.c` and `errors.h` in this order.\n'
  printf 'pub const SOURCE_HASH: str = "%s"\n\n' "$(hash start.c memory.s clib.c errors.h)"
  printf 'const OBJECT: str =\n'
  base64 -w 112 "$work/all.o" | sed 's/.*/  "&"/'
  printf '\nconst C_LIBRARY: str =\n'
  base64 -w 112 "$work/clib.o" | sed 's/.*/  "&"/'
  cat <<'END'

fn decoded(a: AllocRef, encoded: str) -> Result<ByteBuf, AllocError> {
  var size = match base64.decodedLength(encoded, .Standard) { .Ok(n) => n, .Err(_) => 0usize }
  var out = try ByteBuf.withCapacity(a, size)
  try out.pushRepeated(0, size)
  _ = base64.decode(encoded, out.asMutBytes(), .Standard)
  return .Ok(out)
}

/// The relocatable object file. Each function has a section of its own.
pub fn object(a: AllocRef) -> Result<ByteBuf, AllocError> {
  return decoded(a, OBJECT)
}

/// What programs from `silk cc` can use on top of [`object`].
pub fn cLibrary(a: AllocRef) -> Result<ByteBuf, AllocError> {
  return decoded(a, C_LIBRARY)
}
END
} > "$here/../elf_static_start.silk"
