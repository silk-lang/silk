# WebAssembly runtime benchmarks

Run these from the repository root with a self-hosted Silk compiler, a Wasm-capable LLVM installation, `wasm-ld` and Node.js 22 or later.

```sh
p=examples/bench/wasm
out=build/wasm-bench
SILK=silk bash "$p/build.sh" "$out"
node "$p/check.mjs" "$out"/{direct,scalar,llvm,full}
node "$p/check-library.mjs" "$out"/{direct,scalar,llvm,full}
node "$p/check-mixed.mjs" "$out"/{direct,scalar,llvm,full}
node "$p/check-streams.mjs" "$out"/{direct,scalar,llvm,full}
for suite in workloads holdout library transfer mixed streams; do
  node "$p/bench.mjs" "$suite" 25 "$out/$suite.json" \
    "$out/llvm/$suite.wasm" "$out/direct/$suite.wasm" \
    "$out/full/$suite.wasm" "$out/scalar/$suite.wasm"
done
```

The first suite covers text, imaging, audio, bitmap operations, histograms, decimal parsing, edit distance, irregular reads, filtering and fractal arithmetic. The second suite was set aside during optimization. Its first four cases exercise related loops on different inputs and operations. Its last four cover heap sort, graph traversal, binary search and a prime sieve. The third suite calls standard library functions for alpha compositing, point transforms, lossy UTF-8 decoding and source scanning. The holdout UTF-8 workload counts non-continuation bytes in synthetic input and assumes valid text for interpreting that count as a length. It does no UTF-8 validation.

Each output column follows the module order on the command line. Each row gives median nanoseconds per operation, including the in-Wasm batch loop. Lower times are better. The final line gives geometric means of each column divided by column two. A ratio above one favors the second module. Use an odd number of measured rounds. Pin Node to one available core for less noise.

The harness gives every module the same seeded inputs. It shuffles workloads and modules, warms up for five rounds, and checks every batch result for agreement. Each call processes a series of decreasing lengths that repeats every 32 iterations. Timings exclude compilation, instantiation and the host input copy. The JSON output includes raw measurements, module order and batch sizes.

The separate check script compares reductions and edit distance with JavaScript answers for short, extreme and tail inputs ending at the memory boundary. The build script keeps the LLVM intermediate objects in a fresh directory under the output path. It uses the normal LLVM backend and full LTO, both with SIMD128, plus Direct with and without it.

The fourth suite, `transfer`, was set aside before rounds 12–16. It combines network byte order, rectangle math, pixel opacity and Unicode scalar checks with dependent reads and a quoted-delimiter parser. The inputs intentionally include malformed text. These six workloads now belong to the public benchmark set.

`check-library.mjs` computes independent reference answers for the library and transfer suites. It covers byte order, exact rounding, valid and malformed UTF-8, quote and escape state, tails, empty inputs, and a batch that crosses the 32-iteration length cycle.

The fifth suite, `mixed`, was set aside before rounds 17–21. Five cases exercise different byte permutations, field comparisons, unsigned energy, Hamming distance and unsigned correlation. Three cover run counting, palette lookup and line comments. The random input contains relatively few punctuation bytes, which matters for the scanners.

`check-mixed.mjs` compares all eight cases, bitmap intersection, network byte order, Unicode scalar validation and quoted delimiters with JavaScript reference implementations. It places inputs at the end of linear memory and exercises dense punctuation, escape sequences across vector boundaries, high unsigned values and short tails.

The sixth suite, `streams`, adds a coarse histogram, token hashing, squared and absolute error, mismatch counting, word rotation, a rolling hash and streak detection. It was set aside before rounds 22–26. These cases mix related vector operations with stateful scalar loops.

`check-streams.mjs` uses independent JavaScript answers for these cases and tests the original histogram and pixel opacity with inputs ending exactly at the memory boundary. It covers repeated bins, maximum byte differences in both directions, zero lengths and tails around vector widths.
