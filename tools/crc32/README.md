# Regenerating the x86-64 CRC32 and FNV-1a blocks

The compiler includes the generated source for both intrinsics. Regenerate
a block only after changing its C implementation or updating the toolchain.
Run from the Silk repository root. Select `crc32` or `fnv1a` as the routine.

```sh
routine=crc32
silk --root tools -o /tmp/generate tools/$routine/generate.silk
BLOCK=/tmp/$routine.bin /tmp/generate clang-18 objcopy ld
cc -O2 tools/$routine/check.c -o /tmp/check-$routine
/tmp/check-$routine /tmp/$routine.bin
```

The [shared generator](../generate_x86.silk) invokes the supplied C compiler,
binary extractor and ELF linker. They default to `clang`, `objcopy` and `ld`.
The checked-in blocks use Clang 18.1.8. Other versions may emit different
machine code. Set `BLOCK` to save the raw bytes before word padding for the
native check. The check exercises each implementation supported by the CPU.
