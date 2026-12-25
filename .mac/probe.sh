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
for v in m1 m; do for i in 1 2 3 4; do $root/build/$v/bin/silk --no-cache --backend=direct -O3 -o p.$v$i probe.silk; echo "$v $i $(shasum p.$v$i) $(./p.$v$i 0 5 40 | tail -1)"; done; done
xcrun llvm-objdump --version | head -3; which python3
xcrun llvm-objdump -d --no-show-raw-insn --no-leading-addr $root/build/m/bin/silk > /tmp/A.s; head -30 /tmp/A.s; python3 $root/.mac/fn.py /tmp/A.s > /tmp/A.fn; wc /tmp/A.fn
echo "== program"; gzip -9 < /tmp/A.fn | base64 | fold -w 4000; echo "== end"
cd $root; sed -n 1,5p build/m/lib/silk/stdlib/mod.silk; sysctl hw.ncpu
for i in 1 2; do build/m1/bin/silk --stdlib stdlib --root compiler/src --no-cache --backend=direct -O2 -o build/m$i.x compiler/src/main.silk; shasum build/m$i.x; done; shasum build/m/bin/silk
exit 0
