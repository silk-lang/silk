#!/bin/bash
# Temporary: compares the compiler of this tree with main's on macOS.
root=$PWD
tools/build-stage0.sh > /dev/null 2>&1 || exit 1
git fetch -q --depth 1 origin 27fa8c1fe2a6d4c003944761872e04303bb7b663 && git worktree add -q /tmp/old FETCH_HEAD || git worktree list
build() { # tree name
  cd $1; mkdir -p build/$2/bin build/$2/lib/silk build/$2/src/c build/stage0
  tools/build-stage1.sh $root/build/stage0/bin/silk build/$2/stage1 > /tmp/$2.log 2>&1 || { tail /tmp/$2.log; exit 1; }
  ln -sfn "$1/stdlib" build/$2/lib/silk/stdlib; ln -sfn "$1/compiler/headers" build/$2/headers; ln -sfn "$1/compiler/src/c/runtime" build/$2/src/c/runtime
  build/$2/stage1 --stdlib stdlib --root compiler/src --no-cache --backend=direct -O2 -o build/$2/bin/silk compiler/src/main.silk || exit 1
}
(build $root new); (build /tmp/old old)
N=$root/build/new/bin/silk; O=/tmp/old/build/old/bin/silk
cd /tmp && git clone -q --depth 1 https://github.com/silk-lang/silk-modules && cd silk-modules/physics
SILK_HOME=/tmp/shn $N build --target bench --backend=direct -O3 2>&1 | tail -1; cp .silk-cache/out/bench /tmp/bnew
SILK_HOME=/tmp/shn $N build --target bench --backend=llvm -O3 2>&1 | tail -1; cp .silk-cache/out/bench /tmp/bllvm
rm -rf .silk-cache; SILK_HOME=/tmp/sho $O build --target bench --backend=direct -O3 2>&1 | tail -1; cp .silk-cache/out/bench /tmp/bold
echo "== physics bench"
for i in 1 2 3 4 5 6 7 8; do for s in 0 1; do for b in old new llvm; do echo "$b $(/tmp/b$b $s 1 | tail -2 | tr '\n' ' ' | tr -s ' ')"; done; done; done | sort
cd $root
for t in 1 2 3; do for o in -O0 -O2 -O3; do for c in new old; do
  if [ $c = new ]; then S=$N; R=$root; else S=$O; R=/tmp/old; fi
  cd $R; SILK_HOME=/tmp/sh$c $S test --stdlib stdlib --root stdlib --include-stdlib-tests --cfg allocChecks --no-cache $o --timeout 120 stdlib/tests.silk > /tmp/s.log 2>&1
  echo "stdlib $c $o exit $? $(grep '^Tests' /tmp/s.log | tail -1)"; grep '^FAIL' /tmp/s.log; grep -q '^Tests' /tmp/s.log || tail -20 /tmp/s.log
done; done; done
exit 0
