# Inflate benchmark

Measures how fast `silk.compress.inflate` decodes gzip and how fast `silk.compress.checksum`
computes CRC-32, against system zlib, zlib-ng and libdeflate on the same bytes. It is not a CI
gate and asserts nothing about time: run it by hand when you change the decoder, the checksums or
the code the compiler generates for them. From the repository root:

```sh
silk task --manifest-path ci/silk.toml --stdlib stdlib bench inflate \
  --compiler build/silkc --clang "$(command -v clang)" --callgrind --before /path/to/main/stdlib
```

`--compiler` builds the Silk program with `--optimization speed --debug false`, and `--clang` is
the Clang it links with. `--before` adds `silk before` rows for the same program built against
another standard library, such as a checkout of `main`. `--callgrind` adds instructions per output
byte and needs valgrind. `--only silk,zlib` runs some of the implementations (`silk`,
`silk-before`, `zlib`, `zlib-ng`, `libdeflate`), `--passes` and `--rounds` set how often each
runs (5 and 5), and `--json <file>` also writes the results as JSON. The task needs `curl`, a C
compiler `cc` with the system's zlib development files, and `cmake` for zlib-ng and libdeflate.

## What it measures

The corpus is 306 npm tarballs: `typescript`, `next`, `react-dom`, `lodash`, `@types/node` and
`@esbuild/linux-x64`, which the table lists one by one, and 300 packages of at most 256 KiB from
the dependency trees of `next`, `express`, `webpack`, `eslint`, `jest` and `vite`.
`corpus.lock.json` pins each tarball by version, URL and SHA-512. The task downloads each one
once, as a cached step of the `ci` package that refuses bytes with another digest. `--relock`
first rebuilds the lock from the registry's newest releases.

Every implementation decodes each tarball fully in memory:

| Mode    | What runs                                                                    |
| ------- | ---------------------------------------------------------------------------- |
| `chunk` | Decode into one 64 KiB output buffer that every step reuses.                 |
| `whole` | Decode into one output buffer that holds the whole output.                   |
| `crc`   | Only the CRC-32 of the decoded bytes, without the decoder.                   |

libdeflate has no streaming decoder, so it has no `chunk` row. Each decoder verifies the gzip
CRC-32 as part of the decode, and the task stops when a run's output length or CRC-32 for a
tarball is not the one the tarball's gzip trailer records.

A pass runs every implementation once, so a busy machine slows all of them alike. A tarball's
time is its fastest round of all passes. A group's MB/s is its output bytes over the sum of those
times. Instructions per byte are a callgrind run of two rounds minus a run of one, over the
decoded bytes.

zlib is the system's library. zlib-ng 2.2.4 and libdeflate 1.24 are pinned releases that the
task builds from source with their default options, as cached steps, so every machine measures
the same code.

## Files

| File               | What it holds                                                      |
| ------------------ | ------------------------------------------------------------------ |
| `corpus.lock.json` | The pinned tarballs.                                               |
| `src/main.silk`    | The Silk program.                                                  |
| `baseline.c`       | The same program for zlib, zlib-ng or libdeflate, one per build.   |

The task itself is `ci/src/bench/InflateBench.silk`, with the lock in `NpmCorpus.silk` and the C
library builds in `CLibrary.silk` beside it. The pack the programs read, the C baselines and the
callgrind output are written to `ci/build/inflate-benchmark`.
