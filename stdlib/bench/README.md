# Measuring a batch

Run the [Levenshtein example](../../examples/bench/main.silk) from the repository root.

```sh
silk --stdlib "$PWD/stdlib" --root examples/bench -O3 -o /tmp/silk-bench examples/bench/main.silk
/tmp/silk-bench > samples.jsonl
```

The example checks two warmups and records nine batches of 1,024 distances each. Each batch must return a checksum of 3,072. The program writes the median nanoseconds per distance to stderr. Each JSON line on stdout retains the name, iteration count, warmup count, checksum and chronological **nanoseconds per batch** in `samplesNs`. Divide by `iterations` for a per-operation time.

## Measuring another workload

1. Set up state and allocate sample storage outside the timed section. Write a callback with signature `*fn(&mut T, usize) -> u64` that runs the requested iteration count and returns a checksum based on the results.
2. Call `bench.measure<T>(&mut state, callback, options, samples)`. Warmups use the same state and checksum as timed batches. Reset mutable inputs as required. Discard samples on error.
3. Call `bench.summarize(samples, scratch)` with a separate scratch slice at least as long as the input. This preserves sample order and reports minimum, median, nearest-rank p95, maximum and mean in nanoseconds per batch.
4. Use `std.bench.report.appendJson` to append one complete record to a `ByteBuf`. Keep compiler revision, target, backend and optimization flags with the measurements.

## Comparing runs

`std.bench.statistics.compare(baseline, candidate, tolerance, work, ratios)` compares independent samples of **the same workload and batch size**. Both samples must be nonempty and every baseline duration must be positive. Supply a `u64` work slice as long as the larger sample and a separate `f64` slice for the bootstrap ratios. Its length determines the draw count. The minimum is 40. Use several thousand for more stable interval estimates.

The ratio is the candidate median divided by the baseline median. A ratio of 0.8 means 20% less elapsed time. The percentile bootstrap uses seed 42 and reports a central interval of approximately 95%. With tolerance 0.02 the verdict is faster if the entire interval lies below 0.98, slower if it lies above 1.02, and inconclusive otherwise. Resampling cannot correct for warm caches, throttling or background work. Repeat runs in alternating order and inspect the raw samples.

## Keep a history

Append the example's stdout to one JSON Lines file per experiment. The history reader accepts both unlabelled records and records from `std.bench.report.appendRun(out, name, options, samples, run)`. A `report.Run` contains the revision, machine identifier and build profile, such as `direct-O3`. Keep the profile consistent across revisions.

```sh
/tmp/silk-bench >> runs.jsonl
silk --stdlib "$PWD/stdlib" --root examples/bench -O3 -o /tmp/silk-history examples/bench/history.silk
/tmp/silk-history runs.jsonl
```

[History](history.silk) owns the parsed sample data. `History.parse(a, bytes)` handles CRLF, blank lines and a final record without a newline. `History.load(a, path)` reads the complete file first. Each trimmed record has a 1 MiB limit and accepts up to 65,536 unsigned timings. The reader reports the one-based physical line of malformed records. Use trusted, size-limited input files.

`history.rows()` preserves input order. `history.previous(i)` returns the previous matching index. `history.compare(i, j, tolerance, scratch, draws)` uses the same bootstrap as above. Comparisons require explicit machine and profile values, equal benchmark names, checksums, iteration counts and warmup counts. Unlabelled samples can still be summarized and displayed with `history.markdown(a)`. The report gives batch durations and iteration counts separately.
