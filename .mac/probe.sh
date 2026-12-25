#!/bin/bash
# Temporary: finds out where the Mac differs from the emulator.
root=$PWD
tools/build-stage0.sh || exit 1
mkdir -p build/m/bin build/m/lib/silk build/m/src/c build/m1/bin
tools/build-stage1.sh build/stage0/bin/silk build/m/stage1 || exit 1
ls -la build/m/ build/stage0/bin
build/m/stage1 --stdlib stdlib --root compiler/src --no-cache --backend=direct -O2 -o build/m/bin/silk compiler/src/main.silk || exit 1
ln -sfn "$root/stdlib" build/m/lib/silk/stdlib; ln -sfn "$root/compiler/headers" build/m/headers; ln -sfn "$root/compiler/src/c/runtime" build/m/src/c/runtime
cp -R build/m/lib build/m/headers build/m/src build/m1/; cp build/m/stage1 build/m1/bin/silk
export SILK_HOME=/tmp/sh
cd /tmp && git clone -q --depth 1 https://github.com/silk-lang/silk-modules && cd silk-modules
mkdir -p /tmp/w/gfx_math /tmp/w/graphics_math; cp physics/src/*.silk /tmp/w; cp gfx_math/*.silk /tmp/w/gfx_math; cp graphics_math/*.silk /tmp/w/graphics_math; cp $root/.mac/probe/probe.silk /tmp/w
cd /tmp/w
for v in m1 m; do $root/build/$v/bin/silk --no-cache --backend=direct -O3 -o p.$v probe.silk; shasum p.$v; done
$root/build/m/bin/silk --no-cache --backend=llvm -O3 -o p.llvm probe.silk
for a in "0 5 40" "1 60 90" "0 20 20" "1 400 60" "0 60 100"; do for v in m1 m llvm; do echo "$a $v $(./p.$v $a | tail -1)"; done; done
cd /tmp/silk-modules/physics
for v in m1 m; do rm -rf .silk-cache; $root/build/$v/bin/silk build --target bench --backend=direct -O3 | tail -1; shasum .silk-cache/out/bench; cp .silk-cache/out/bench /tmp/b$v; done
for v in m1 m; do for s in 4 0 1; do /tmp/b$v $s 1; done; done
echo "== program"; gzip -9 < /tmp/bm | base64 | fold -w 4000 > /tmp/b64; wc /tmp/b64; cat /tmp/b64; echo "== end"
exit 0
