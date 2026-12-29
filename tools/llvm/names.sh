#!/bin/sh
# The functions of LLVM's C interface that the compiler looks up.
set -eu
grep -oE '"LLVM[A-Za-z0-9]+\\0"' "$(dirname "$0")/../../compiler/src/backend/llvm_native.silk" | sed -e 's/^"//' -e 's/\\0"$//' | sort -u
