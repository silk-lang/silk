# Native x86-64 runtime benchmarks

Run from the repository root on x86-64 Linux. The Silk compiler needs LLVM support for the two LLVM variants. Pick an available CPU for `taskset`.

```bash
export SILK=/path/to/silk
export OUT=build/native-bench
bash examples/bench/x86/build.sh direct
bash examples/bench/x86/build.sh llvm
bash examples/bench/x86/build.sh full
taskset -c 2 python3 examples/bench/x86/measure.py run 31 direct,llvm,full
```

To compare two compiler revisions, build another label with the older compiler and put it first in the timing command. Any label except `llvm` or `full` uses Direct.

```bash
SILK=/path/to/older/silk bash examples/bench/x86/build.sh base
taskset -c 2 python3 examples/bench/x86/measure.py comparison 31 base,direct,llvm,full
```

The six newer suites share all 46 kernels and repetition counts with [the Wasm benchmarks](../wasm). The adapter replaces the entry point, omits the Wasm memory import and fills the same two input buffers. The other 13 cases cover hashes, checksums, encoders and edit distance. All builds use `-O3` and the default CPU target. The `full` variant adds LLVM full LTO.

Each trial shuffles suite and variant order. Two complete warmups precede measurement. Each process times batches internally, excluding compilation, startup and input generation. The repository edit-distance benchmark supplies its own median of nine batch times. Each row reports median nanoseconds per repetition, then the first variant's time divided by each other variant's time. The geometric mean gives equal weight to each case. The runner checks every checksum across all samples and writes raw per-repetition times to `$OUT/<label>.json`.

For a subset, pass the same suite names after the build label and after the timing variants. Choices are `streams`, `mixed`, `transfer`, `library`, `workloads`, `holdout`, `suite` and `bench`.

## Independent correctness checks

```bash
bash examples/bench/x86/check.sh
# On CPUs with x86-64-v3 support
bash examples/bench/x86/check.sh -march=x86-64-v3
```

The C reference checks 46 Silk functions on multiple input patterns, starting offsets and lengths. It compares strided writes against a reference buffer. For reductions it uses read-only buffers and inaccessible pages to catch writes and reads past the end. This check needs GCC.

## Mixed Silk and C calls

Silk calls a C helper 20 million times, then C calls a Silk export 20 million
times. By default, each call consumes the previous result. Pass `sum` to
apply the same helpers to independent inputs and accumulate their results.
Each run checks both directions against the same reference checksum and
exits with status zero on success.

```bash
src=examples/bench/x86/interop
mkdir -p "$OUT"
"$SILK" --backend=direct -O3 --root "$src" --stdlib stdlib --no-cache \
  "$src/main.silk" "$src/api.c" -o "$OUT/interop"
time "$OUT/interop"
time "$OUT/interop" sum
objdump -d --disassemble=v_loop "$OUT/interop"
objdump -d --disassemble=c_loop "$OUT/interop"
objdump -d --disassemble=v_sum "$OUT/interop"
objdump -d --disassemble=c_sum "$OUT/interop"
```

Look for arithmetic inside all four loops. The calls to `c_leaf` and `hook`
should disappear, while the exported definitions remain available to other
callers. When comparing revisions, time the executables separately from
compilation and check the exit status on every run.
