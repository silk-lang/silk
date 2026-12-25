#!/bin/bash
# Temporary: builds the compiler of this tree on macOS and measures it.
set -x
root=$PWD
tools/build-stage0.sh || exit 1
mkdir -p build/m/bin build/m/lib/silk build/m/src/c
tools/build-stage1.sh build/stage0/bin/silk build/m/stage1 || exit 1
build/m/stage1 --stdlib stdlib --root compiler/src --no-cache --backend=direct -O2 -o build/m/bin/silk compiler/src/main.silk || exit 1
ln -sfn "$root/stdlib" build/m/lib/silk/stdlib
ln -sfn "$root/compiler/headers" build/m/headers
ln -sfn "$root/compiler/src/c/runtime" build/m/src/c/runtime
S=$root/build/m/bin/silk
export SILK_HOME=/tmp/sh
set +x
cd $root/.mac/slp
for b in direct llvm; do $S --no-cache --backend=$b -O3 -o x$b main.silk; done
echo "== small solver"
for i in 1 2 3 4 5; do for b in direct llvm; do echo "$b $(./x$b)"; done; done
cd $root/.mac/lanes
for b in direct llvm; do for l in 0 2 3; do $S --no-cache --backend=$b -O$l -o app main.silk && ./app; echo "lanes $b $l exit $?"; done; done
cd /tmp && git clone -q --depth 1 https://github.com/silk-lang/silk-modules && cd silk-modules/physics
for b in direct llvm; do $S build --target bench --backend=$b -O3 2>&1 | tail -1; cp .silk-cache/out/bench /tmp/b$b; done
echo "== physics bench"
for i in 1 2 3 4 5 6; do for s in 0 1; do for b in direct llvm; do echo "$b $(/tmp/b$b $s 1 | tail -2 | tr '\n' ' ' | tr -s ' ')"; done; done; done | sort
if [ "$1" = all ]; then
  $S test 2>&1 | tail -2; $S test -O3 2>&1 | tail -2
  cd $root
  for n in backend lang c driver; do for o in -O0 -O2 -O3; do
    $S test --stdlib stdlib --root compiler/src --cfg allocChecks --no-cache $o --timeout 120 compiler/src/$n/mod.silk > /tmp/$n$o.log 2>&1
    echo "$n $o exit $? $(grep '^Tests' /tmp/$n$o.log | tail -1)"; grep '^FAIL' /tmp/$n$o.log
  done; done
  for o in -O0 -O2 -O3; do
    $S test --stdlib stdlib --root stdlib --include-stdlib-tests --cfg allocChecks --no-cache $o --timeout 120 stdlib/tests.silk > /tmp/s$o.log 2>&1
    echo "stdlib $o exit $? $(grep '^Tests' /tmp/s$o.log | tail -1)"; grep '^FAIL' /tmp/s$o.log
  done
fi
exit 0
