# M2 Clang `-E` Token-Equivalence Oracle & Header Manifest

Prepared against bundled Clang `23.1.5` (`~/.silk/toolchains/0.1.0-dev.118+c0512f3f0a62/lib/silk/llvm/bin/llvm clang`) on `aarch64-apple-darwin` (Apple M1 Max, 10 cores).


> **Note on Clang `-std=c94`**: Clang rejects `-std=c94` and uses `-std=iso9899:199409`; `silk cc` maps `-std=c94` and `-std=iso9899:199409` identically.


## 1. Pinned Platform Header Sets (6 Sets × 7 `-std` Modes = 42/42 PASS)

| Header Set | Files | Bytes | Tree SHA-256 | Clang `-E` (`c89..c23`) |
| --- | ---: | ---: | --- | --- |
| `macos-sdk-27.2` | 3480 | 33,537,949 | `99a3616eef18e10372bc8730095c9b688908c3935faf8474cc2ab36fad2e0095` | 7/7 PASS |
| `clang-resource-23.1.5` | 303 | 15,180,317 | `4d881395a1d3f68e05c8caf3c20b31fbb4c69253c5c3748c192bb44dd428beae` | 7/7 PASS |
| `zig-glibc-aarch64` | 1549 | 9,668,899 | `f68677f7339511442afb3c8bf3ab379fe7db595c973365341e8cdfcea412dab3` | 7/7 PASS |
| `zig-musl-x86_64` | 233 | 486,791 | `cc3904f391b5f9f5ae04580f6493292bb4f402bdf516bcd751e7cf9721e60549` | 7/7 PASS |
| `zig-wasi-libc` | 343 | 733,646 | `bc543876209de65217636ef6b5d4203b497a6fc0e3e7edb81607e2b6da2166e3` | 7/7 PASS |
| `zig-windows-mingw` | 1613 | 67,710,389 | `a86f61212e731ab19410b320d0653726cb207f7591fee51513d36fde6d4e5423` | 7/7 PASS |

## 2. Pinned Real C Projects (103 TUs × 7 `-std` Modes [+ WAMR `gnu11`] = 770/770 PASS)

| Project | Units | Modes | Result | Notes |
| --- | ---: | --- | --- | --- |
| `wamr` | 49 | c89, c90, c94, c99, c11, c17, c23, gnu11 | **392/392 PASS** | units list: `/tmp/silk-cc-m2-oracle/units/wamr.txt` |
| `corpus-native` | 35 | c89, c90, c94, c99, c11, c17, c23 | **245/245 PASS** | units list: `/tmp/silk-cc-m2-oracle/units/corpus-native.txt` |
| `tree-sitter-silk` | 2 | c89, c90, c94, c99, c11, c17, c23 | **14/14 PASS** | units list: `/tmp/silk-cc-m2-oracle/units/tree-sitter-silk.txt` |
| `sqlite-3.54.1` | 2 | c89, c90, c94, c99, c11, c17, c23 | **14/14 PASS** | units list: `/tmp/silk-cc-m2-oracle/units/sqlite-3.54.1.txt` |
| `zlib-1.3.1` | 15 | c89, c90, c94, c99, c11, c17, c23 | **105/105 PASS** | units list: `/tmp/silk-cc-m2-oracle/units/zlib-1.3.1.txt` |

## 3. Bundled Clang `23.1.5` `-E` Timing Baseline on WAMR (49 Darwin Units)

| Mode | Jobs | Median Wall Time | Trials (s) |
| --- | ---: | ---: | --- |
| `-std=gnu11` | `-j1` | **3.347 s** | `[3.1363, 3.6677, 3.3473]` |
| `-std=gnu11` | `-j10` | **0.670 s** | `[0.5964, 0.6704, 0.787]` |
| `-std=c11` | `-j1` | **3.142 s** | `[2.9183, 3.1419, 3.1554]` |
| `-std=c11` | `-j10` | **0.630 s** | `[0.6307, 0.6305, 0.6052]` |

## 4. Predefined Macro Tables (`-dM -E`)

Generated for 6 targets (`aarch64-apple-darwin`, `aarch64-unknown-linux-gnu`, `x86_64-unknown-linux-musl`, `wasm32-wasi`, `wasm32-wasip1`, `x86_64-pc-windows-gnu`) × 8 modes (`c89`, `c90`, `c94`, `c99`, `c11`, `c17`, `c23`, `gnu11`) in `/tmp/silk-cc-m2-oracle/predefs/`.


## 5. Classic `mcpp` Validation Pattern Oracle (12 Units × 7 `-std` Modes = 84/84 PASS)

Stored in `/tmp/silk-cc-m2-oracle/mcpp-patterns/` with Clang `-E` outputs in `/tmp/silk-cc-m2-oracle/outputs/mcpp-patterns/<std>/`:

- `01_trigraphs_and_splicing.c`: 7/7 PASS
- `02_c90_slash_slash_comment.c`: 7/7 PASS
- `03_digraphs_and_stringize.c`: 7/7 PASS
- `04_stringize_spacing_escaping.c`: 7/7 PASS
- `05_token_pasting_and_placemarker.c`: 7/7 PASS
- `06_prosser_rescanning_bluepaint.c`: 7/7 PASS
- `07_func_macro_args_and_newlines.c`: 7/7 PASS
- `08_variadic_and_va_opt.c`: 7/7 PASS
- `09_if_expr_edge_cases.c`: 7/7 PASS
- `10_line_and_pragma.c`: 7/7 PASS
- `11_maximal_munch_and_pp_numbers.c`: 7/7 PASS
- `12_cond_elifdef_c23.c`: 7/7 PASS
