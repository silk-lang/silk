# M5 `LIB-H` 5-C-Library Hosted Header & C23 Symbol Compliance Report

Empirically measured against the five pinned platform C library header trees (`docs/cc-m2-oracle-manifest.md`) using BOTH bundled Clang `23.1.5` (oracle) AND **`silk cc`** (`-nostdinc -fsyntax-only` with `compiler/headers/c` + each library's pinned `-isystem` roots) across all 7 ISO modes (`c89`, `c90`, `c94` [`iso9899:199409`], `c99`, `c11`, `c17`, `c23`). Decimal floating-point (`_Decimal*`) and Annex H (`_FloatN*`) are excluded until M9; WASI `<setjmp.h>` is excluded until M6 (LLVM path).

This report records **exact ground truth** per platform C library: missing C23 headers and missing C23 symbols are reported transparently rather than papered over (§9.15 `LIB-H`).

## 1. 5-C-Library Hosted Header Matrix (18 ISO C23 Hosted Headers × 7 `-std` Modes)

| Library | Target Triple | Shipped (M5 Scope) | Missing Headers | M5 Exclusions / Notes | Clang 23.1.5 Oracle (`c89..c23`) | `silk cc` M5 Gate (`c89..c23`) |
| --- | --- | ---: | --- | --- | ---: | ---: |
| `macos-sdk-27.2` | Apple libSystem (`aarch64-apple-darwin`) | 16/18 | `<threads.h>`, `<uchar.h>` | — | **112/112** | **112/112** |
| `zig-glibc-aarch64` | glibc (`aarch64-unknown-linux-gnu`) | 18/18 | None | — | **126/126** | **126/126** |
| `zig-musl-x86_64` | musl (`x86_64-unknown-linux-musl`) | 18/18 | None | — | **126/126** | **126/126** |
| `zig-windows-mingw` | Windows / MinGW (`x86_64-pc-windows-gnu`) | 17/18 | `<threads.h>` | — | **119/119** | **119/119** |
| `zig-wasi-libc` | wasi-libc (`wasm32-wasip1`) | 17/18 | None | `<setjmp.h>` deferred to M6 (LLVM path); `<signal.h>` requires `-D_WASI_EMULATED_SIGNAL` (7/7 PASS with macro; bare `#error`s by design) | **119/119** (`-D_WASI_EMULATED_SIGNAL`) | **119/119** (`-D_WASI_EMULATED_SIGNAL`) |
| **Total (M5 Scope)** | **5 platform C libraries** | **86/90** | **4 unshipped** | **1 M6-deferred** | **602/602 (100%)** | **602/602 (100%)** |

### Per-Header Compilation Matrix (`7/7` = passes `c89`, `c90`, `c94`, `c99`, `c11`, `c17`, `c23`)

| Header | `macos-sdk-27.2` | `zig-glibc-aarch64` | `zig-musl-x86_64` | `zig-windows-mingw` | `zig-wasi-libc` |
| --- | :---: | :---: | :---: | :---: | :---: |
| `<assert.h>` | 7/7 | 7/7 | 7/7 | 7/7 | 7/7 |
| `<complex.h>` | 7/7 | 7/7 | 7/7 | 7/7 | 7/7 |
| `<ctype.h>` | 7/7 | 7/7 | 7/7 | 7/7 | 7/7 |
| `<errno.h>` | 7/7 | 7/7 | 7/7 | 7/7 | 7/7 |
| `<fenv.h>` | 7/7 | 7/7 | 7/7 | 7/7 | 7/7 |
| `<inttypes.h>` | 7/7 | 7/7 | 7/7 | 7/7 | 7/7 |
| `<locale.h>` | 7/7 | 7/7 | 7/7 | 7/7 | 7/7 |
| `<math.h>` | 7/7 | 7/7 | 7/7 | 7/7 | 7/7 |
| `<setjmp.h>` | 7/7 | 7/7 | 7/7 | 7/7 | M6-deferred |
| `<signal.h>` | 7/7 | 7/7 | 7/7 | 7/7 | 7/7 (`-D_WASI_EMULATED_SIGNAL`) |
| `<stdio.h>` | 7/7 | 7/7 | 7/7 | 7/7 | 7/7 |
| `<stdlib.h>` | 7/7 | 7/7 | 7/7 | 7/7 | 7/7 |
| `<string.h>` | 7/7 | 7/7 | 7/7 | 7/7 | 7/7 |
| `<threads.h>` | not shipped | 7/7 | 7/7 | not shipped | 7/7 |
| `<time.h>` | 7/7 | 7/7 | 7/7 | 7/7 | 7/7 |
| `<uchar.h>` | not shipped | 7/7 | 7/7 | 7/7 | 7/7 |
| `<wchar.h>` | 7/7 | 7/7 | 7/7 | 7/7 | 7/7 |
| `<wctype.h>` | 7/7 | 7/7 | 7/7 | 7/7 | 7/7 |

## 2. Symbol-by-Symbol C23 Compliance Summary (`-std=c23`, 136 Audited Symbols)

Legend: `YES` = declared/defined by library under `-std=c23` (with `__STDC_WANT_IEC_60559_EXT__=1`), `NO` = missing from library header, `NO_HDR` = enclosing header not shipped by library, `EXCL` = deferred to M6 (`<setjmp.h>` on WASI).

| Library | Present (`YES`) | Missing in Shipped Header (`NO`) | Enclosing Header Absent (`NO_HDR`) | M6 Deferred (`EXCL`) |
| --- | ---: | ---: | ---: | ---: |
| `macos-sdk-27.2` | 67 | 57 | 12 | 0 |
| `zig-glibc-aarch64` | 136 | 0 | 0 | 0 |
| `zig-musl-x86_64` | 71 | 65 | 0 | 0 |
| `zig-windows-mingw` | 74 | 57 | 5 | 0 |
| `zig-wasi-libc` | 67 | 67 | 0 | 2 |

### Per-Library Missing C23 Symbols (Reported, Not Papered Over)

#### `macos-sdk-27.2` — Apple libSystem (`aarch64-apple-darwin`) (69 missing / unshipped out of 136)

- **`<fenv.h>`**: `fegetmode` (C23), `fesetmode` (C23), `fesetexcept` (C23), `fetestexceptflag` (C23)
- **`<inttypes.h>`**: `PRIb32` (C23), `PRIB32` (C23), `SCNb32` (C23)
- **`<math.h>`**: `roundeven` (C23), `fromfp` (C23), `ufromfp` (C23), `fromfpx` (C23), `ufromfpx` (C23), `canonicalize` (C23), `fmaximum` (C23), `fminimum` (C23), `fmaximum_num` (C23), `fminimum_num` (C23), `fmaximum_mag` (C23), `fminimum_mag` (C23), `fadd` (C23), `fsub` (C23), `fmul` (C23), `fdiv` (C23), `ffma` (C23), `fsqrt` (C23), `acospi` (C23), `asinpi` (C23), `atanpi` (C23), `atan2pi` (C23), `cospi` (C23), `sinpi` (C23), `tanpi` (C23), `exp2m1` (C23), `exp10` (C23), `exp10m1` (C23), `log2p1` (C23), `log10p1` (C23), `logp1` (C23), `rsqrt` (C23), `compoundn` (C23), `pown` (C23), `powr` (C23), `rootn` (C23), `totalorder` (C23), `totalordermag` (C23), `getpayload` (C23), `setpayload` (C23), `setpayloadsig` (C23)
- **`<setjmp.h>`**: `setjmp` (C89)
- **`<stdlib.h>`**: `strfromd` (C23), `strfromf` (C23), `strfroml` (C23), `free_sized` (C23), `free_aligned_sized` (C23), `memalignment` (C23)
- **`<string.h>`**: `memset_explicit` (C23)
- **`<threads.h>`** *(header not shipped)*: `thrd_create` (C11), `mtx_init` (C11), `cnd_init` (C11), `tss_create` (C11), `call_once` (C11)
- **`<time.h>`**: `timespec_getres` (C23)
- **`<uchar.h>`** *(header not shipped)*: `mbrtoc16` (C11), `c16rtomb` (C11), `mbrtoc32` (C11), `c32rtomb` (C11), `mbrtoc8` (C23), `c8rtomb` (C23), `char8_t` (C23)

#### `zig-glibc-aarch64` — glibc (`aarch64-unknown-linux-gnu`) (0 missing / unshipped out of 136)


#### `zig-musl-x86_64` — musl (`x86_64-unknown-linux-musl`) (65 missing / unshipped out of 136)

- **`<fenv.h>`**: `fegetmode` (C23), `fesetmode` (C23), `fesetexcept` (C23), `fetestexceptflag` (C23)
- **`<inttypes.h>`**: `PRIb32` (C23), `PRIB32` (C23), `SCNb32` (C23)
- **`<math.h>`**: `roundeven` (C23), `fromfp` (C23), `ufromfp` (C23), `fromfpx` (C23), `ufromfpx` (C23), `canonicalize` (C23), `fmaximum` (C23), `fminimum` (C23), `fmaximum_num` (C23), `fminimum_num` (C23), `fmaximum_mag` (C23), `fminimum_mag` (C23), `fadd` (C23), `fsub` (C23), `fmul` (C23), `fdiv` (C23), `ffma` (C23), `fsqrt` (C23), `acospi` (C23), `asinpi` (C23), `atanpi` (C23), `atan2pi` (C23), `cospi` (C23), `sinpi` (C23), `tanpi` (C23), `exp2m1` (C23), `exp10` (C23), `exp10m1` (C23), `log2p1` (C23), `log10p1` (C23), `logp1` (C23), `rsqrt` (C23), `compoundn` (C23), `pown` (C23), `powr` (C23), `rootn` (C23), `totalorder` (C23), `totalordermag` (C23), `getpayload` (C23), `setpayload` (C23), `setpayloadsig` (C23)
- **`<stdlib.h>`**: `strfromd` (C23), `strfromf` (C23), `strfroml` (C23), `free_sized` (C23), `free_aligned_sized` (C23), `memalignment` (C23)
- **`<string.h>`**: `strdup` (C23), `strndup` (C23), `memccpy` (C23), `memset_explicit` (C23)
- **`<time.h>`**: `timespec_getres` (C23), `gmtime_r` (C23), `localtime_r` (C23), `timegm` (C23)
- **`<uchar.h>`**: `mbrtoc8` (C23), `c8rtomb` (C23), `char8_t` (C23)

#### `zig-windows-mingw` — Windows / MinGW (`x86_64-pc-windows-gnu`) (62 missing / unshipped out of 136)

- **`<complex.h>`**: `CMPLX` (C11), `CMPLXF` (C11), `CMPLXL` (C11)
- **`<fenv.h>`**: `fegetmode` (C23), `fesetmode` (C23), `fesetexcept` (C23), `fetestexceptflag` (C23)
- **`<inttypes.h>`**: `PRIb32` (C23), `PRIB32` (C23), `SCNb32` (C23)
- **`<math.h>`**: `roundeven` (C23), `fromfp` (C23), `ufromfp` (C23), `fromfpx` (C23), `ufromfpx` (C23), `canonicalize` (C23), `fmaximum` (C23), `fminimum` (C23), `fmaximum_num` (C23), `fminimum_num` (C23), `fmaximum_mag` (C23), `fminimum_mag` (C23), `fadd` (C23), `fsub` (C23), `fmul` (C23), `fdiv` (C23), `ffma` (C23), `fsqrt` (C23), `exp2m1` (C23), `exp10` (C23), `exp10m1` (C23), `log2p1` (C23), `log10p1` (C23), `logp1` (C23), `rsqrt` (C23), `compoundn` (C23), `pown` (C23), `powr` (C23), `rootn` (C23), `totalorder` (C23), `totalordermag` (C23), `getpayload` (C23), `setpayload` (C23), `setpayloadsig` (C23)
- **`<stdlib.h>`**: `aligned_alloc` (C11), `strfromd` (C23), `strfromf` (C23), `strfroml` (C23), `free_sized` (C23), `free_aligned_sized` (C23)
- **`<threads.h>`** *(header not shipped)*: `thrd_create` (C11), `mtx_init` (C11), `cnd_init` (C11), `tss_create` (C11), `call_once` (C11)
- **`<time.h>`**: `timespec_getres` (C23), `gmtime_r` (C23), `localtime_r` (C23), `timegm` (C23)
- **`<uchar.h>`**: `mbrtoc8` (C23), `c8rtomb` (C23), `char8_t` (C23)

#### `zig-wasi-libc` — wasi-libc (`wasm32-wasip1`) (67 missing / unshipped out of 136)

- **`<fenv.h>`**: `fegetmode` (C23), `fesetmode` (C23), `fesetexcept` (C23), `fetestexceptflag` (C23)
- **`<inttypes.h>`**: `PRIb32` (C23), `PRIB32` (C23), `SCNb32` (C23)
- **`<math.h>`**: `roundeven` (C23), `fromfp` (C23), `ufromfp` (C23), `fromfpx` (C23), `ufromfpx` (C23), `canonicalize` (C23), `fmaximum` (C23), `fminimum` (C23), `fmaximum_num` (C23), `fminimum_num` (C23), `fmaximum_mag` (C23), `fminimum_mag` (C23), `fadd` (C23), `fsub` (C23), `fmul` (C23), `fdiv` (C23), `ffma` (C23), `fsqrt` (C23), `acospi` (C23), `asinpi` (C23), `atanpi` (C23), `atan2pi` (C23), `cospi` (C23), `sinpi` (C23), `tanpi` (C23), `exp2m1` (C23), `exp10` (C23), `exp10m1` (C23), `log2p1` (C23), `log10p1` (C23), `logp1` (C23), `rsqrt` (C23), `compoundn` (C23), `pown` (C23), `powr` (C23), `rootn` (C23), `totalorder` (C23), `totalordermag` (C23), `getpayload` (C23), `setpayload` (C23), `setpayloadsig` (C23)
- **`<signal.h>`**: `signal` (C89), `raise` (C89), `sig_atomic_t` (C89)
- **`<stdlib.h>`**: `strfromd` (C23), `strfromf` (C23), `strfroml` (C23), `free_sized` (C23), `free_aligned_sized` (C23), `memalignment` (C23)
- **`<string.h>`**: `strndup` (C23), `memccpy` (C23), `memset_explicit` (C23)
- **`<time.h>`**: `timespec_getres` (C23), `gmtime_r` (C23), `localtime_r` (C23), `timegm` (C23)
- **`<uchar.h>`**: `mbrtoc8` (C23), `c8rtomb` (C23), `char8_t` (C23)

## 3. Complete Symbol-by-Symbol Matrix (136 Symbols across 18 Headers)

| Header | Symbol | Kind | Edition | `macos-sdk-27.2` | `zig-glibc-aarch64` | `zig-musl-x86_64` | `zig-windows-mingw` | `zig-wasi-libc` |
| --- | --- | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| `<assert.h>` | `assert` | macro | C89 | YES | YES | YES | YES | YES |
| `<complex.h>` | `CMPLX` | macro | C11 | YES | YES | YES | NO | YES |
| `<complex.h>` | `CMPLXF` | macro | C11 | YES | YES | YES | NO | YES |
| `<complex.h>` | `CMPLXL` | macro | C11 | YES | YES | YES | NO | YES |
| `<complex.h>` | `cabs` | fn | C99 | YES | YES | YES | YES | YES |
| `<complex.h>` | `cexp` | fn | C99 | YES | YES | YES | YES | YES |
| `<complex.h>` | `csqrt` | fn | C99 | YES | YES | YES | YES | YES |
| `<complex.h>` | `creal` | fn | C99 | YES | YES | YES | YES | YES |
| `<complex.h>` | `cimag` | fn | C99 | YES | YES | YES | YES | YES |
| `<ctype.h>` | `isalpha` | fn | C89 | YES | YES | YES | YES | YES |
| `<ctype.h>` | `isblank` | fn | C99 | YES | YES | YES | YES | YES |
| `<ctype.h>` | `isdigit` | fn | C89 | YES | YES | YES | YES | YES |
| `<ctype.h>` | `tolower` | fn | C89 | YES | YES | YES | YES | YES |
| `<errno.h>` | `errno` | macro | C89 | YES | YES | YES | YES | YES |
| `<errno.h>` | `EDOM` | macro | C89 | YES | YES | YES | YES | YES |
| `<errno.h>` | `ERANGE` | macro | C89 | YES | YES | YES | YES | YES |
| `<errno.h>` | `EILSEQ` | macro | C94 | YES | YES | YES | YES | YES |
| `<fenv.h>` | `feclearexcept` | fn | C99 | YES | YES | YES | YES | YES |
| `<fenv.h>` | `fegetenv` | fn | C99 | YES | YES | YES | YES | YES |
| `<fenv.h>` | `fesetround` | fn | C99 | YES | YES | YES | YES | YES |
| `<fenv.h>` | `fegetmode` | fn | C23 | NO | YES | NO | NO | NO |
| `<fenv.h>` | `fesetmode` | fn | C23 | NO | YES | NO | NO | NO |
| `<fenv.h>` | `fesetexcept` | fn | C23 | NO | YES | NO | NO | NO |
| `<fenv.h>` | `fetestexceptflag` | fn | C23 | NO | YES | NO | NO | NO |
| `<inttypes.h>` | `PRId64` | macro | C99 | YES | YES | YES | YES | YES |
| `<inttypes.h>` | `PRIb32` | macro | C23 | NO | YES | NO | NO | NO |
| `<inttypes.h>` | `PRIB32` | macro | C23 | NO | YES | NO | NO | NO |
| `<inttypes.h>` | `SCNb32` | macro | C23 | NO | YES | NO | NO | NO |
| `<inttypes.h>` | `imaxabs` | fn | C99 | YES | YES | YES | YES | YES |
| `<inttypes.h>` | `strtoimax` | fn | C99 | YES | YES | YES | YES | YES |
| `<inttypes.h>` | `wcstoimax` | fn | C99 | YES | YES | YES | YES | YES |
| `<locale.h>` | `setlocale` | fn | C89 | YES | YES | YES | YES | YES |
| `<locale.h>` | `localeconv` | fn | C89 | YES | YES | YES | YES | YES |
| `<math.h>` | `sin` | fn | C89 | YES | YES | YES | YES | YES |
| `<math.h>` | `sqrt` | fn | C89 | YES | YES | YES | YES | YES |
| `<math.h>` | `fma` | fn | C99 | YES | YES | YES | YES | YES |
| `<math.h>` | `roundeven` | fn | C23 | NO | YES | NO | NO | NO |
| `<math.h>` | `fromfp` | fn | C23 | NO | YES | NO | NO | NO |
| `<math.h>` | `ufromfp` | fn | C23 | NO | YES | NO | NO | NO |
| `<math.h>` | `fromfpx` | fn | C23 | NO | YES | NO | NO | NO |
| `<math.h>` | `ufromfpx` | fn | C23 | NO | YES | NO | NO | NO |
| `<math.h>` | `canonicalize` | fn | C23 | NO | YES | NO | NO | NO |
| `<math.h>` | `fmaximum` | fn | C23 | NO | YES | NO | NO | NO |
| `<math.h>` | `fminimum` | fn | C23 | NO | YES | NO | NO | NO |
| `<math.h>` | `fmaximum_num` | fn | C23 | NO | YES | NO | NO | NO |
| `<math.h>` | `fminimum_num` | fn | C23 | NO | YES | NO | NO | NO |
| `<math.h>` | `fmaximum_mag` | fn | C23 | NO | YES | NO | NO | NO |
| `<math.h>` | `fminimum_mag` | fn | C23 | NO | YES | NO | NO | NO |
| `<math.h>` | `fadd` | fn | C23 | NO | YES | NO | NO | NO |
| `<math.h>` | `fsub` | fn | C23 | NO | YES | NO | NO | NO |
| `<math.h>` | `fmul` | fn | C23 | NO | YES | NO | NO | NO |
| `<math.h>` | `fdiv` | fn | C23 | NO | YES | NO | NO | NO |
| `<math.h>` | `ffma` | fn | C23 | NO | YES | NO | NO | NO |
| `<math.h>` | `fsqrt` | fn | C23 | NO | YES | NO | NO | NO |
| `<math.h>` | `acospi` | fn | C23 | NO | YES | NO | YES | NO |
| `<math.h>` | `asinpi` | fn | C23 | NO | YES | NO | YES | NO |
| `<math.h>` | `atanpi` | fn | C23 | NO | YES | NO | YES | NO |
| `<math.h>` | `atan2pi` | fn | C23 | NO | YES | NO | YES | NO |
| `<math.h>` | `cospi` | fn | C23 | NO | YES | NO | YES | NO |
| `<math.h>` | `sinpi` | fn | C23 | NO | YES | NO | YES | NO |
| `<math.h>` | `tanpi` | fn | C23 | NO | YES | NO | YES | NO |
| `<math.h>` | `exp2m1` | fn | C23 | NO | YES | NO | NO | NO |
| `<math.h>` | `exp10` | fn | C23 | NO | YES | NO | NO | NO |
| `<math.h>` | `exp10m1` | fn | C23 | NO | YES | NO | NO | NO |
| `<math.h>` | `log2p1` | fn | C23 | NO | YES | NO | NO | NO |
| `<math.h>` | `log10p1` | fn | C23 | NO | YES | NO | NO | NO |
| `<math.h>` | `logp1` | fn | C23 | NO | YES | NO | NO | NO |
| `<math.h>` | `rsqrt` | fn | C23 | NO | YES | NO | NO | NO |
| `<math.h>` | `compoundn` | fn | C23 | NO | YES | NO | NO | NO |
| `<math.h>` | `pown` | fn | C23 | NO | YES | NO | NO | NO |
| `<math.h>` | `powr` | fn | C23 | NO | YES | NO | NO | NO |
| `<math.h>` | `rootn` | fn | C23 | NO | YES | NO | NO | NO |
| `<math.h>` | `totalorder` | fn | C23 | NO | YES | NO | NO | NO |
| `<math.h>` | `totalordermag` | fn | C23 | NO | YES | NO | NO | NO |
| `<math.h>` | `getpayload` | fn | C23 | NO | YES | NO | NO | NO |
| `<math.h>` | `setpayload` | fn | C23 | NO | YES | NO | NO | NO |
| `<math.h>` | `setpayloadsig` | fn | C23 | NO | YES | NO | NO | NO |
| `<setjmp.h>` | `setjmp` | macro | C89 | NO | YES | YES | YES | EXCL |
| `<setjmp.h>` | `longjmp` | fn | C89 | YES | YES | YES | YES | EXCL |
| `<signal.h>` | `signal` | fn | C89 | YES | YES | YES | YES | NO |
| `<signal.h>` | `raise` | fn | C89 | YES | YES | YES | YES | NO |
| `<signal.h>` | `sig_atomic_t` | type | C89 | YES | YES | YES | YES | NO |
| `<stdio.h>` | `printf` | fn | C89 | YES | YES | YES | YES | YES |
| `<stdio.h>` | `snprintf` | fn | C99 | YES | YES | YES | YES | YES |
| `<stdio.h>` | `fopen` | fn | C89 | YES | YES | YES | YES | YES |
| `<stdio.h>` | `fread` | fn | C89 | YES | YES | YES | YES | YES |
| `<stdio.h>` | `fwrite` | fn | C89 | YES | YES | YES | YES | YES |
| `<stdio.h>` | `vfscanf` | fn | C99 | YES | YES | YES | YES | YES |
| `<stdlib.h>` | `malloc` | fn | C89 | YES | YES | YES | YES | YES |
| `<stdlib.h>` | `free` | fn | C89 | YES | YES | YES | YES | YES |
| `<stdlib.h>` | `qsort` | fn | C89 | YES | YES | YES | YES | YES |
| `<stdlib.h>` | `bsearch` | fn | C89 | YES | YES | YES | YES | YES |
| `<stdlib.h>` | `aligned_alloc` | fn | C11 | YES | YES | YES | NO | YES |
| `<stdlib.h>` | `quick_exit` | fn | C11 | YES | YES | YES | YES | YES |
| `<stdlib.h>` | `at_quick_exit` | fn | C11 | YES | YES | YES | YES | YES |
| `<stdlib.h>` | `strfromd` | fn | C23 | NO | YES | NO | NO | NO |
| `<stdlib.h>` | `strfromf` | fn | C23 | NO | YES | NO | NO | NO |
| `<stdlib.h>` | `strfroml` | fn | C23 | NO | YES | NO | NO | NO |
| `<stdlib.h>` | `free_sized` | fn | C23 | NO | YES | NO | NO | NO |
| `<stdlib.h>` | `free_aligned_sized` | fn | C23 | NO | YES | NO | NO | NO |
| `<stdlib.h>` | `memalignment` | fn | C23 | NO | YES | NO | YES | NO |
| `<string.h>` | `memcpy` | fn | C89 | YES | YES | YES | YES | YES |
| `<string.h>` | `memmove` | fn | C89 | YES | YES | YES | YES | YES |
| `<string.h>` | `memset` | fn | C89 | YES | YES | YES | YES | YES |
| `<string.h>` | `strchr` | fn | C89 | YES | YES | YES | YES | YES |
| `<string.h>` | `strstr` | fn | C89 | YES | YES | YES | YES | YES |
| `<string.h>` | `strdup` | fn | C23 | YES | YES | NO | YES | YES |
| `<string.h>` | `strndup` | fn | C23 | YES | YES | NO | YES | NO |
| `<string.h>` | `memccpy` | fn | C23 | YES | YES | NO | YES | NO |
| `<string.h>` | `memset_explicit` | fn | C23 | NO | YES | NO | YES | NO |
| `<threads.h>` | `thrd_create` | fn | C11 | NO_HDR | YES | YES | NO_HDR | YES |
| `<threads.h>` | `mtx_init` | fn | C11 | NO_HDR | YES | YES | NO_HDR | YES |
| `<threads.h>` | `cnd_init` | fn | C11 | NO_HDR | YES | YES | NO_HDR | YES |
| `<threads.h>` | `tss_create` | fn | C11 | NO_HDR | YES | YES | NO_HDR | YES |
| `<threads.h>` | `call_once` | fn | C11 | NO_HDR | YES | YES | NO_HDR | YES |
| `<time.h>` | `time` | fn | C89 | YES | YES | YES | YES | YES |
| `<time.h>` | `strftime` | fn | C89 | YES | YES | YES | YES | YES |
| `<time.h>` | `timespec_get` | fn | C11 | YES | YES | YES | YES | YES |
| `<time.h>` | `timespec_getres` | fn | C23 | NO | YES | NO | NO | NO |
| `<time.h>` | `gmtime_r` | fn | C23 | YES | YES | NO | NO | NO |
| `<time.h>` | `localtime_r` | fn | C23 | YES | YES | NO | NO | NO |
| `<time.h>` | `timegm` | fn | C23 | YES | YES | NO | NO | NO |
| `<uchar.h>` | `mbrtoc16` | fn | C11 | NO_HDR | YES | YES | YES | YES |
| `<uchar.h>` | `c16rtomb` | fn | C11 | NO_HDR | YES | YES | YES | YES |
| `<uchar.h>` | `mbrtoc32` | fn | C11 | NO_HDR | YES | YES | YES | YES |
| `<uchar.h>` | `c32rtomb` | fn | C11 | NO_HDR | YES | YES | YES | YES |
| `<uchar.h>` | `mbrtoc8` | fn | C23 | NO_HDR | YES | NO | NO | NO |
| `<uchar.h>` | `c8rtomb` | fn | C23 | NO_HDR | YES | NO | NO | NO |
| `<uchar.h>` | `char8_t` | type | C23 | NO_HDR | YES | NO | NO | NO |
| `<wchar.h>` | `wcslen` | fn | C94 | YES | YES | YES | YES | YES |
| `<wchar.h>` | `mbrtowc` | fn | C94 | YES | YES | YES | YES | YES |
| `<wchar.h>` | `swprintf` | fn | C94 | YES | YES | YES | YES | YES |
| `<wchar.h>` | `wcschr` | fn | C94 | YES | YES | YES | YES | YES |
| `<wctype.h>` | `iswalpha` | fn | C94 | YES | YES | YES | YES | YES |
| `<wctype.h>` | `towlower` | fn | C94 | YES | YES | YES | YES | YES |
| `<wctype.h>` | `wctype` | fn | C94 | YES | YES | YES | YES | YES |
