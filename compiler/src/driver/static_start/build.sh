#!/bin/sh
# Rebuild `../elf_static_start.vel` from `start.c` and `memory.s`. Needs Clang, LLD and llvm-objcopy.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
"${CLANG:-clang}" --target=x86_64-linux-gnu -O2 -fPIE -ffreestanding -fno-stack-protector \
  -fno-asynchronous-unwind-tables -ffunction-sections -fdata-sections -fno-ident -fno-addrsig \
  -Wall -Wextra -Werror -c "$here/start.c" -o "$work/start.o"
"${CLANG:-clang}" --target=x86_64-linux-gnu -c "$here/memory.s" -o "$work/memory.o"
"${LLD:-ld.lld}" -r --strip-all -o "$work/all.o" "$work/start.o" "$work/memory.o" 2>/dev/null \
  || "${LLD:-ld.lld}" -r -o "$work/all.o" "$work/start.o" "$work/memory.o"
"${OBJCOPY:-llvm-objcopy}" --strip-unneeded "$work/all.o"
{
  cat <<'END'
// Start-up code for Linux executables that do not need libc (`driver.elf_static_start`).
// Generated from `static_start/` by `static_start/build.sh`. Do not edit.
import std.collections.bytes { ByteBuf }
import std.encoding.base64 as base64
import std.mem.allocator { AllocRef }
import std.mem.layout { AllocError }

END
  printf '/// SHA-256 of `start.c` followed by `memory.s`.\n'
  printf 'pub const SOURCE_HASH: str = "%s"\n\n' "$(cat "$here/start.c" "$here/memory.s" | sha256sum | cut -d' ' -f1)"
  printf 'const OBJECT: str =\n'
  base64 -w 112 "$work/all.o" | sed 's/.*/  "&"/'
  cat <<'END'

/// The relocatable object file. Each function has a section of its own.
pub fn object(a: AllocRef) -> Result<ByteBuf, AllocError> {
  const encoded: str = OBJECT
  size := match base64.decodedLength(encoded, .Standard) { .Ok(n) => n, .Err(_) => 0usize }
  out := try ByteBuf.withCapacity(a, size)
  try out.pushRepeated(0, size)
  _ := base64.decode(encoded, out.asMutBytes(), .Standard)
  return .Ok(out)
}
END
} > "$here/../elf_static_start.vel"
