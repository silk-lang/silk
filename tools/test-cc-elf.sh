#!/bin/sh
# Linux x86-64 integration checks for the installed driver, both backends
# and independent ELF producers/consumers. Requires clang, lld, binutils
# and llvm-dwarfdump on PATH (install the Clang, LLD and LLVM packages).
set -eu
silk=$(realpath "${1:?usage: tools/test-cc-elf.sh /path/to/silk}")
export SILK_NO_LLVM_DAEMON=1
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
cd "$dir"

# Exercise stdin and quoted includes without creating a source file named "-".
printf '#define WORD 123\n' > value.h
printf '#include "value.h"\nint n = WORD;\n' | "$silk" cc -E -P - | grep -q 'int n = 123;'
"$silk" cc --version | grep -q 'silk cc'

# These inputs test C semantics, including a change of signedness with a warm cache.
printf '/* \377 */\nstatic const char bytes[] = "\377";\n' > main.c
cat >>main.c <<'C'
#include <stdint.h>
#include <unistd.h>
#include <limits.h>
#include <sys/stat.h>
#ifdef __CHAR_UNSIGNED__
#define HIGH 255
#else
#define HIGH (-1)
#endif
extern int undefined_if_emitted(void);
static inline int never_used(void) { return undefined_if_emitted(); }
static inline int high(void) { return bytes[0]; }
static int (*const get_byte)(void) = high;
char aligned_byte __attribute__((aligned(4 * sizeof(void *))));
int main(void) {
  if (get_byte() != HIGH || '\xff' != HIGH || (char)255 != HIGH) return 1;
  if ((signed char)255 != -1 || (unsigned char)255 != 255) return 2;
  if ((uintptr_t)&aligned_byte % 32 || (CHAR_MIN == 0) != (HIGH == 255)) return 3;
  if (mknod("fifo", S_IFIFO | 0600, 0) || mknodat(-100, "fifo2", S_IFIFO | 0600, 0)) return 4;
  return HIGH == 255 ? 0 : 5;
}
C
ar rcs empty.o
cat > entry.c <<'C'
extern int used(void);
int main(void) { return used() != 42; }
C
cat > lib.c <<'C'
static int n;
__attribute__((constructor)) static void init(void) { n = 42; }
static int read_n(void) { return n; }
int (*reader)(void) = read_n;
int used(void) { return reader(); }
__attribute__((retain)) int retained(void) { return 7; }
int unused(void) { return 0; }
C
clang -gdwarf-5 -ffunction-sections -fdata-sections -c entry.c lib.c
ar rcs library.a lib.o
printf 'extern int missing(void); int dead(void) {return missing();}\n' > dead.c
clang -ffunction-sections -c dead.c
for be in direct llvm; do
  cc() { "$silk" cc --backend="$be" "$@"; }
  cc -std=gnu99 -O0 -fsigned-char -funsigned-char main.c empty.o -o probe 2>log
  test ! -s log || { cat log; exit 1; }
  ./probe
  test -p fifo
  test -p fifo2
  unlink fifo
  unlink fifo2
  cc -std=gnu99 -O0 -funsigned-char -fsigned-char main.c empty.o -o probe
  status=0
  ./probe || status=$?
  test "$status" = 5
  unlink fifo
  unlink fifo2
  cc entry.o library.a -Wl,--gc-sections,--no-gc-sections -o all
  nm all | grep -q ' T unused$'
  cc entry.o library.a dead.o -Wl,--gc-sections -o live 2>log
  test ! -s log || { cat log; exit 1; }
  ./live
  nm live > symbols
  grep -q ' T retained$' symbols
  if grep -Eq ' (dead|unused|missing)$' symbols; then exit 1; fi
  for exe in all live; do
    llvm-dwarfdump --verify "$exe"
    for pair in main:entry.c used:lib.c; do
      addr=$(nm "$exe" | awk -v sym="${pair%:*}" '$3 == sym {print $1}')
      llvm-dwarfdump --lookup="0x$addr" "$exe" | grep -Fq "${pair#*:}"
    done
  done
done
# Exercise a real failed retry. The native diagnostic must survive it.
if cc entry.o library.a dead.o -o fail 2>log; then exit 1; fi
grep -q 'undefined symbol: missing' log
grep -q 'retrying with Clang and ld.lld' log
test -z "$(find fail.units -name '*.c' -o -name '*.s' -o -name '*.map')"
