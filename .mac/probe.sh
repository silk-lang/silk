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
$root/build/m/bin/silk --no-cache --backend=direct -O3 -o p.m probe.silk; ./p.m 0 5 40 | tail -1
xcrun llvm-objdump -d --no-leading-addr $root/build/m/bin/silk > /tmp/A.s
for f in _silk_7backend11ssa_folding__floatHolds _silk_7backend13ssa_null_arms__skip _silk_1c10const_eval__parseFloatSpelling; do awk -v n="<$f>:" '$0==n{p=1;print;next} /^</{p=0} p' /tmp/A.s | grep -v nop; done
exit 0
