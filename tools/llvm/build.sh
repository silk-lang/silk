#!/bin/sh
# Builds the LLVM library that a release for Linux brings along, from the sources of LLVM:
#   tools/llvm/build.sh counting <directory>            a library that counts what runs, for `train.sh`
#   tools/llvm/build.sh release <directory> <profile>   the library, optimized for that profile
# Each writes `libsilk-llvm.so` to the directory. `release` also writes the licence.
#
# It has only what the compiler asks of LLVM: the functions that `backend/llvm_native.silk` names, some of them
# from `extension.cpp`, and the targets below. The build is that of LLVM with fewer parts, so the code it makes is the same.
#
# Needs clang, lld, llvm (for llvm-profdata), compiler-rt, cmake 3.20, ninja, python3 and a static libstdc++.
# Build on an old Linux: the library runs with the glibc that it was built with, or a later one.
set -eu
[ $# -ge 2 ] || { sed -n '2,5s/^# *//p' "$0" >&2; exit 2; }
unset CDPATH
targets='X86;AArch64;WebAssembly'
root=$(cd "$(dirname "$0")/../.." && pwd)
stage=$1
mkdir -p "$2"
dir=$(cd "$2" && pwd)
version=$(sed 's/-.*//' "$root/tools/llvm/version")
sha=0b58557a6d32ceee97c8d533a59b9212d87e0fc4d2833924eb6c611247db2f2a
src=$dir/llvm-project-$version.src

case $stage in
  counting) flags=-fprofile-generate ;;
  release)
    profile=$(cd "$(dirname "$3")" && pwd)/$(basename "$3")
    flags="-fprofile-use=$profile -Wno-profile-instr-unprofiled -Wno-profile-instr-out-of-date -Wno-backend-plugin" ;;
  *) echo "unknown stage $stage" >&2; exit 2 ;;
esac

if [ ! -d "$src/llvm" ]; then
  curl -fsSL --retry 3 -o "$dir/llvm.tar.xz" \
    "https://github.com/llvm/llvm-project/releases/download/llvmorg-$version/llvm-project-$version.src.tar.xz"
  echo "$sha  $dir/llvm.tar.xz" | sha256sum -c -
  tar -xJf "$dir/llvm.tar.xz" -C "$dir" --exclude='*/test' --exclude='*/unittests' \
    "llvm-project-$version.src/llvm" "llvm-project-$version.src/cmake" "llvm-project-$version.src/third-party"
  rm "$dir/llvm.tar.xz"
  # Everything is hidden but the C interface. (LLVM_BUILD_LLVM_DYLIB below shows the functions that start a target.)
  sed -i -e 's/^  extern "C" {  */  _Pragma("GCC visibility push(default)") extern "C" { /' \
    -e 's/^  }$/  } _Pragma("GCC visibility pop")/' "$src/llvm/include/llvm-c/ExternC.h"
  [ "$(grep -c 'GCC visibility' "$src/llvm/include/llvm-c/ExternC.h")" = 2 ]
fi

# Nothing in LLVM throws, so nothing has to find its way back through these functions.
common="-O2 -DNDEBUG -fvisibility=hidden -fno-semantic-interposition -ffunction-sections -fdata-sections -fno-plt"
common="$common -fno-unwind-tables -fno-asynchronous-unwind-tables -DLLVM_BUILD_LLVM_DYLIB $flags"
link="-shared -fuse-ld=lld -static-libstdc++ -static-libgcc -Wl,--gc-sections -Wl,--icf=all -Wl,-O2 -Wl,-z,now"
link="$link -Wl,-Bsymbolic -Wl,--hash-style=gnu"
if [ "$stage" = counting ]; then link="$link -fprofile-generate"; else link="$link -Wl,-s"; fi
# What is missing here would otherwise show at the end of a long build.
echo '#include <iostream>
int silk_trial(int x) { std::cout << x; return x; }' > "$dir/trial.cpp"
# shellcheck disable=SC2086
"${CLANGXX:-clang++}" $common -fPIC $link "$dir/trial.cpp" -o "$dir/trial.so" -lpthread -ldl -lm
# The C++ headers of today no longer include <cstdint> for those of LLVM 18.
cmake -G Ninja -S "$src/llvm" -B "$dir/$stage" -DCMAKE_BUILD_TYPE=Release \
  -DCMAKE_C_COMPILER="${CLANG:-clang}" -DCMAKE_CXX_COMPILER="${CLANGXX:-clang++}" \
  -DCMAKE_C_FLAGS_RELEASE="$common" -DCMAKE_CXX_FLAGS_RELEASE="$common -include cstdint" -DCMAKE_POSITION_INDEPENDENT_CODE=ON \
  -DLLVM_TARGETS_TO_BUILD="$targets" -DLLVM_USE_LINKER=lld -DLLVM_ENABLE_ASSERTIONS=OFF \
  -DLLVM_ENABLE_ZLIB=OFF -DLLVM_ENABLE_ZSTD=OFF -DLLVM_ENABLE_LIBXML2=OFF -DLLVM_ENABLE_TERMINFO=OFF \
  -DLLVM_ENABLE_LIBEDIT=OFF -DLLVM_ENABLE_LIBPFM=OFF -DLLVM_ENABLE_Z3_SOLVER=OFF -DLLVM_ENABLE_FFI=OFF \
  -DLLVM_ENABLE_BACKTRACES=OFF -DLLVM_ENABLE_CRASH_OVERRIDES=OFF -DLLVM_ENABLE_PLUGINS=OFF \
  -DLLVM_INCLUDE_TESTS=OFF -DLLVM_INCLUDE_EXAMPLES=OFF -DLLVM_INCLUDE_BENCHMARKS=OFF -DLLVM_INCLUDE_DOCS=OFF \
  -DLLVM_BUILD_TOOLS=OFF -DLLVM_BUILD_UTILS=OFF

parts="LLVMPasses LLVMBitWriter LLVMBitReader LLVMLinker LLVMTarget LLVMCore"
for target in $(echo "$targets" | tr ';' ' '); do
  parts="$parts LLVM${target}CodeGen LLVM${target}AsmParser LLVM${target}Desc LLVM${target}Info"
done
# Shows every file that a newer compiler refuses, not only the first.
# shellcheck disable=SC2086
ninja -k 0 -C "$dir/$stage" $parts

# shellcheck disable=SC2086
"${CLANGXX:-clang++}" -std=c++17 $common -include cstdint -fno-rtti -fno-exceptions -fPIC -D__STDC_CONSTANT_MACROS \
  -D__STDC_FORMAT_MACROS -D__STDC_LIMIT_MACROS -I"$src/llvm/include" -I"$dir/$stage/include" \
  -c "$root/tools/llvm/extension.cpp" -o "$dir/$stage/extension.o"

"$root/tools/llvm/names.sh" > "$dir/$stage/names"
kept=$dir/$stage/extension.o
if [ "$stage" = counting ]; then
  # The compiler ends without running what libraries leave for the end, so `train.sh` calls this.
  cat > "$dir/$stage/save.c" <<'C'
int __llvm_profile_write_file(void);
__attribute__((visibility("default"))) int silk_profile_save(void) { return __llvm_profile_write_file(); }
C
  "${CLANG:-clang}" -O1 -fPIC -c "$dir/$stage/save.c" -o "$dir/$stage/save.o"
  kept="$kept $dir/$stage/save.o"
  echo silk_profile_save >> "$dir/$stage/names"
fi
{ echo '{ global:'; sed 's/$/;/' "$dir/$stage/names"; echo 'local: *; };'; } > "$dir/$stage/exports"
# shellcheck disable=SC2046,SC2086
"${CLANGXX:-clang++}" -o "$dir/libsilk-llvm.so" $link $kept $(sed 's/^/-Wl,-u,/' "$dir/$stage/names") \
  -Wl,--start-group "$dir/$stage"/lib/libLLVM*.a -Wl,--end-group -Wl,--version-script="$dir/$stage/exports" \
  -lpthread -ldl -lm
# The compiler treats a function that it does not find as a target that LLVM lacks.
if [ "$stage" = release ] && objdump -T "$dir/libsilk-llvm.so" | grep 'UND.*GLIBC_2\.\(3[5-9]\|[4-9][0-9]\)'; then
  echo "the library needs a newer glibc than the compiler" >&2; exit 1
fi
nm -D --defined-only "$dir/libsilk-llvm.so" | awk '{ print $3 }' | sort -u > "$dir/$stage/exported"
missing=$(sort -u "$dir/$stage/names" | comm -23 - "$dir/$stage/exported")
[ -z "$missing" ] || { echo "not in the library: $missing" >&2; exit 1; }
[ "$stage" = counting ] || cp "$src/llvm/LICENSE.TXT" "$dir/libsilk-llvm.LICENSE.txt"
ls -l "$dir/libsilk-llvm.so"
