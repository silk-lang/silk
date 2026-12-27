#!/bin/sh
# Makes the objects with which the compiler starts on its own (`compiler.c`), for x86-64 Linux:
#   build-compiler.sh <directory>
# Prints what to add to the command that builds the compiler. Needs Clang.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
out=$(mkdir -p "$1" && cd "$1" && pwd)
clang=${CLANG:-clang}
# `find` looks for names by halves.
sed -n 's/^  {"\([^"]*\)", .*},$/\1/p' "$here/compiler.c" | LC_ALL=C sort -c
"$clang" --target=x86_64-linux-gnu -O2 -fPIE -ffreestanding -fno-stack-protector -fno-asynchronous-unwind-tables \
  -ftls-model=local-exec -fno-ident -Wall -Wextra -Werror -c "$here/compiler.c" -o "$out/own-start.o"
"$clang" --target=x86_64-linux-gnu -x assembler-with-cpp -D_start=own_first -D__silk_rt_start=own_rt_start \
  -c "$here/memory.s" -o "$out/own-memory.o"
echo "$out/own-start.o $out/own-memory.o -Wl,--no-dynamic-linker -Wl,-e,__silk_own_start"
