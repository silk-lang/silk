# Silk C23 Compiler (`silk cc`) — ISO/IEC 9899:2024 Annex J.3 & J.4

> Generated automatically by `compiler/src/c/AnnexJ.silk` (`AnnexJ.renderAllTargets()`)
> from live `semantic.CTarget`, `c.Layout`, `c.Predefs`, `c.Literal`, and `c.BuiltinHeaders` tables.
> Verified byte-identical by `compiler/src/c/AnnexJCases.silk`. Do not hand-edit.

This document answers every implementation-defined behavior in **ISO/IEC 9899:2024 Annex J.3** (J.3.1–J.3.13)
and every locale-specific behavior in **Annex J.4** across all nine supported Silk C compilation triples.

## J.3.1 Translation

- **Identification of diagnostics (5.1.1.3)**: Diagnostics are emitted to `stderr` in `<file>:<line>:<column>: <severity> [Cxxxx]: <message>` format with catalogued diagnostic codes (`compiler/src/c/Diag.silk`), source-line carets, and macro-expansion/include-stack notes.
- **Non-empty sequences of white-space characters (5.1.1.2)**: In translation phase 3, each comment and horizontal white-space run is replaced by a single space character (`0x20`), preserving line boundaries and column spans.
- **Supported language modes (`-std`)**: `c89`, `c90`, `c94` (`iso9899:199409`), `c99`, `c11`, `c17` (`c18`), `c23` (default), plus GNU dialect variants (`gnu89`–`gnu23`).
- **Unrecognized `#pragma` directives (6.10.7)**: Unknown pragmas are ignored (optionally diagnosed under `-Wunknown-pragmas`). Standard `STDC` pragmas (`FP_CONTRACT`, `FENV_ACCESS`, `FENV_ROUND`, `FENV_DEC_ROUND`, `CX_LIMITED_RANGE`) and `#pragma pack` / `#pragma once` are implemented directly.

## J.3.2 Environment

- **Program startup (`main`, 5.1.2.2.1)**: Hosted targets accept `int main(void)` and `int main(int argc, char *argv[])` (and optional `char *envp[]` under GNU mode). Freestanding targets (`-ffreestanding` or standalone `wasm32-unknown-unknown` / `wasm64-unknown-unknown`) accept any designated entry symbol without imposing `main`'s signature.
- **Arguments, environment, interactive devices, and termination status (5.1.2.2.1–5.1.2.2.3, 5.1.2.3)**: Supplied by the target OS and platform C runtime (`argv[0]` is the OS-provided invocation string; `return 0` / `EXIT_SUCCESS` terminates with status `0`; reaching `}` of `main` returns `0` in C99–C23 and leaves status unspecified in C90).
- **Signals and `sig_atomic_t` (7.14)**: Default signal handlers and delivery semantics follow the target OS/libc; `sig_atomic_t` underlying types per triple are listed below.

| Target Triple | Default Mode (`__STDC_HOSTED__`) | `sig_atomic_t` | `sig_atomic_t` size/align (B) | Platform C Runtime |
| --- | --- | --- | --- | --- |
| `aarch64-apple-darwin` | Hosted (`1`) | `int` | 4 / 4 | Apple libSystem |
| `x86_64-apple-darwin` | Hosted (`1`) | `int` | 4 / 4 | Apple libSystem |
| `aarch64-unknown-linux-gnu` | Hosted (`1`) | `int` | 4 / 4 | glibc / musl |
| `x86_64-unknown-linux-gnu` | Hosted (`1`) | `int` | 4 / 4 | glibc / musl |
| `x86_64-pc-windows-msvc` | Hosted (`1`) | `int` | 4 / 4 | Microsoft UCRT |
| `wasm32-unknown-unknown` | Freestanding (`0`) | `long` | 4 / 4 | Freestanding runtime (no hosted libc) |
| `wasm32-wasip1` | Hosted (`1`) | `long` | 4 / 4 | wasi-libc (WASIp1) |
| `wasm32-wasip2` | Hosted (`1`) | `long` | 4 / 4 | wasi-libc (WASIp2) |
| `wasm64-unknown-unknown` | Freestanding (`0`) | `long` | 8 / 8 | Freestanding runtime (no hosted libc) |

## J.3.3 Identifiers

- **Significant initial characters (5.2.4.1, 6.4.2.1)**: Unlimited for both internal and external identifiers; every byte of the identifier spelling is significant.
- **Case distinctions in external identifiers (6.4.2.1)**: External identifiers are case-sensitive on all nine targets.
- **Additional identifier characters (6.4.2.1)**: In C23 mode, Unicode XID_Start / XID_Continue characters and universal character names (`\uXXXX`, `\UXXXXXXXX`) per UAX #31 are accepted; `$` is accepted when GNU extensions are enabled.
- **External symbol prefix (`__USER_LABEL_PREFIX__`)**: Queried live from `c.Predefs.generateStandardPredefs`:

| Target Triple | `__USER_LABEL_PREFIX__` | Object Format |
| --- | --- | --- |
| `aarch64-apple-darwin` | `_` | `macho` |
| `x86_64-apple-darwin` | `_` | `macho` |
| `aarch64-unknown-linux-gnu` | `(empty)` | `elf` |
| `x86_64-unknown-linux-gnu` | `(empty)` | `elf` |
| `x86_64-pc-windows-msvc` | `(empty)` | `coff` |
| `wasm32-unknown-unknown` | `(empty)` | `wasm` |
| `wasm32-wasip1` | `(empty)` | `wasm` |
| `wasm32-wasip2` | `(empty)` | `wasm` |
| `wasm64-unknown-unknown` | `(empty)` | `wasm` |

## J.3.4 Characters

- **Number of bits in a byte (`CHAR_BIT`, 5.2.4.2.1)**: `8` on all nine targets.
- **Source and execution character sets (5.2.1, 6.4.4.4)**: UTF-8 (`__STDC_UTF_16__ == 1`, `__STDC_UTF_32__ == 1`, `__STDC_MB_MIGHT_NEQ_WC__` undefined). `MB_LEN_MAX` is `16`.
- **Multi-character constants (6.4.4.4)**: Non-empty ordinary multi-character constants (`'ab'`, `'abcd'`) pack bytes big-endian (`(acc << 8) | (unsigned char)c`) into `int` (excess leading bytes shift out with a warning).
- **Wide character encodings (`char8_t`, `char16_t`, `char32_t`, `wchar_t`)**: `u8` uses UTF-8 (`unsigned char` in C23, `char` in C11/C17); `u` uses UTF-16 (`uint_least16_t`); `U` uses UTF-32 (`uint_least32_t`); `L` uses UTF-16 on Windows (`16`-bit unsigned `wchar_t`) and UTF-32 on Darwin, Linux, and WebAssembly (`32`-bit `wchar_t`).
- **Mixed-prefix wide string concatenation (C11–C17 `LEG-5`)**: In C11/C17, concatenating an unprefixed string with a prefixed string adopts the prefix; conflicting prefixes are diagnosed.

| Target Triple | `CHAR_BIT` | Plain `char` Signed? | `wchar_t` | `wchar_t` bits / signed | `wint_t` |
| --- | --- | --- | --- | --- | --- |
| `aarch64-apple-darwin` | `8` | signed | `int` | `32` / signed | `int` |
| `x86_64-apple-darwin` | `8` | signed | `int` | `32` / signed | `int` |
| `aarch64-unknown-linux-gnu` | `8` | unsigned | `unsigned int` | `32` / unsigned | `unsigned int` |
| `x86_64-unknown-linux-gnu` | `8` | signed | `int` | `32` / signed | `unsigned int` |
| `x86_64-pc-windows-msvc` | `8` | signed | `unsigned short` | `16` / unsigned | `unsigned short` |
| `wasm32-unknown-unknown` | `8` | signed | `int` | `32` / signed | `int` |
| `wasm32-wasip1` | `8` | signed | `int` | `32` / signed | `int` |
| `wasm32-wasip2` | `8` | signed | `int` | `32` / signed | `int` |
| `wasm64-unknown-unknown` | `8` | signed | `int` | `32` / signed | `int` |

## J.3.5 Integers

- **Signed integer representation (6.2.6.2)**: Pure two's complement on all nine targets with zero padding bits and no trap representations in standard integer types.
- **Extended integer types (6.2.5)**: `__int128` / `unsigned __int128` (16 bytes, align 16 on 64-bit targets) and C23 `_BitInt(N)` / `unsigned _BitInt(N)` (`1 <= N <= BITINT_MAXWIDTH`).
- **Conversion to a signed integer type out of range (6.3.1.3)**: Reduces modulo $2^N$ in two's complement (wrapping) without raising a signal.
- **Bitwise operations on signed integers (6.5)**: Operate directly on the two's complement bit pattern; right shift (`>>`) of a negative signed integer performs an arithmetic (sign-extending) shift.
- **Unsuffixed decimal integer constant typing (`c.Literal.parseIntLiteral` live check)**: For `2147483648` (`2^31`), C90 selects `unsigned long` on 32-bit-`long` targets and `long` on 64-bit-`long` targets, whereas C99–C23 selects `long` (`LP64`) or `long long` (`ILP32`/`LLP64`).

| Target Triple | Model | `short`/`int`/`long`/`llong` (B) | `size_t` | `ptrdiff_t` | `intmax_t` | `_BitInt(128)` (size/align B) | `2147483648` C23 / C90 type |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `aarch64-apple-darwin` | `LP64` | `2/4/8/8` | `unsigned long` | `long` | `long` | 16 / 16 | `long` / `long` |
| `x86_64-apple-darwin` | `LP64` | `2/4/8/8` | `unsigned long` | `long` | `long` | 16 / 8 | `long` / `long` |
| `aarch64-unknown-linux-gnu` | `LP64` | `2/4/8/8` | `unsigned long` | `long` | `long` | 16 / 16 | `long` / `long` |
| `x86_64-unknown-linux-gnu` | `LP64` | `2/4/8/8` | `unsigned long` | `long` | `long` | 16 / 8 | `long` / `long` |
| `x86_64-pc-windows-msvc` | `LLP64` | `2/4/4/8` | `unsigned long long` | `long long` | `long long` | 16 / 8 | `long long` / `unsigned long` |
| `wasm32-unknown-unknown` | `ILP32` | `2/4/4/8` | `unsigned long` | `long` | `long long` | 16 / 8 | `long long` / `unsigned long` |
| `wasm32-wasip1` | `ILP32` | `2/4/4/8` | `unsigned long` | `long` | `long long` | 16 / 8 | `long long` / `unsigned long` |
| `wasm32-wasip2` | `ILP32` | `2/4/4/8` | `unsigned long` | `long` | `long long` | 16 / 8 | `long long` / `unsigned long` |
| `wasm64-unknown-unknown` | `LP64` | `2/4/8/8` | `unsigned long` | `long` | `long long` | 16 / 8 | `long` / `long` |

## J.3.6 Floating Point

- **Binary floating-point representation (5.2.4.2.2, Annex F)**: IEEE 754-2019 (IEC 60559) with `FLT_RADIX == 2`. `float` is IEEE binary32 (`4` B / align `4`), `double` is IEEE binary64 (`8` B / align `8`), and `long double` varies by target ABI (see table below).
- **Evaluation format (`FLT_EVAL_METHOD`, `DEC_EVAL_METHOD`)**: `0` on all nine targets (operations and constants evaluate to the precision and range of their semantic type).
- **Rounding direction and exceptions (5.2.4.2.2, 6.3.1.4–6.3.1.5, 7.6)**: Default rounding is round-to-nearest-ties-to-even (`FE_TONEAREST`). Dynamic rounding and exception flags are controlled via `<fenv.h>` and `#pragma STDC FENV_ACCESS` / `FENV_ROUND` / `FENV_DEC_ROUND`. Contraction (`#pragma STDC FP_CONTRACT`) defaults to `ON` unless disabled.
- **Decimal floating point (`AN-D`) and Annex H (`AN-H`)**: `_Decimal32` (4 B), `_Decimal64` (8 B), `_Decimal128` (16 B) use IEEE 754 Binary Integer Decimal (BID) encoding with preferred quantum exponent preservation. Annex H interchange and extended types (`_Float16`, `_Float32`, `_Float64`, `_Float128`, `_Float32x`, `_Float64x`, `_Float128x`, `_Decimal64x`, `_Decimal128x`) follow IEEE 754-2019.
- **Direction of rounding for out-of-range / inexact conversions (6.3.1.4–6.3.1.5)**: Integer-to-floating and floating-to-floating narrowing round according to the active IEEE rounding mode (`FE_TONEAREST` by default); floating-to-integer truncates toward zero.

| Target Triple | `long double` Format | `long double` (size/align B) | `LDBL_MANT_DIG` | `LDBL_DIG` | `LDBL_DECIMAL_DIG` | `LDBL_MAX_EXP` | `FLT_EVAL_METHOD` |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `aarch64-apple-darwin` | IEEE 754 binary64 | 8 / 8 | `53` | `15` | `17` | `1024` | `0` |
| `x86_64-apple-darwin` | x87 80-bit extended (16-byte slot) | 16 / 16 | `64` | `18` | `21` | `16384` | `0` |
| `aarch64-unknown-linux-gnu` | IEEE 754 binary128 | 16 / 16 | `113` | `33` | `36` | `16384` | `0` |
| `x86_64-unknown-linux-gnu` | x87 80-bit extended (16-byte slot) | 16 / 16 | `64` | `18` | `21` | `16384` | `0` |
| `x86_64-pc-windows-msvc` | IEEE 754 binary64 | 8 / 8 | `53` | `15` | `17` | `1024` | `0` |
| `wasm32-unknown-unknown` | IEEE 754 binary128 | 16 / 16 | `113` | `33` | `36` | `16384` | `0` |
| `wasm32-wasip1` | IEEE 754 binary128 | 16 / 16 | `113` | `33` | `36` | `16384` | `0` |
| `wasm32-wasip2` | IEEE 754 binary128 | 16 / 16 | `113` | `33` | `36` | `16384` | `0` |
| `wasm64-unknown-unknown` | IEEE 754 binary128 | 16 / 16 | `113` | `33` | `36` | `16384` | `0` |

## J.3.7 Arrays and Pointers

- **Integer/pointer conversions (6.3.2.3)**: Converting a pointer to an integer produces its flat virtual/linear address bit-pattern (truncated if narrower, zero-extended if unsigned and wider, sign-extended if signed and wider); converting an integer to a pointer performs the inverse bit-preserving conversion. `uintptr_t` and `intptr_t` are always provided and round-trip any `void *` without loss.
- **Null pointer representation (6.3.2.3)**: All-bits-zero (`((void *)0)` / `nullptr`) on all nine targets.
- **Pointer subtraction and `sizeof` result types (6.5.3.4, 6.5.6)**: `ptrdiff_t` and `size_t` have width equal to the target pointer width (`32` bits on `wasm32-*`, `64` bits on all other targets).
- **Fundamental alignment (`max_align_t`, 6.2.8)**: Matches the target ABI's `max_align_t` and `__BIGGEST_ALIGNMENT__` (table below). Over-aligned types (`alignas(N)` for powers of two up to `2^28`) are supported.

| Target Triple | Pointer (size/align B) | `max_align_t` (size/align B) | `__BIGGEST_ALIGNMENT__` (B) | `size_t` / `ptrdiff_t` |
| --- | --- | --- | --- | --- |
| `aarch64-apple-darwin` | 8 / 8 | 8 / 8 | `8` | `unsigned long` / `long` |
| `x86_64-apple-darwin` | 8 / 8 | 16 / 16 | `16` | `unsigned long` / `long` |
| `aarch64-unknown-linux-gnu` | 8 / 8 | 32 / 16 | `16` | `unsigned long` / `long` |
| `x86_64-unknown-linux-gnu` | 8 / 8 | 32 / 16 | `16` | `unsigned long` / `long` |
| `x86_64-pc-windows-msvc` | 8 / 8 | 8 / 8 | `16` | `unsigned long long` / `long long` |
| `wasm32-unknown-unknown` | 4 / 4 | 32 / 16 | `16` | `unsigned long` / `long` |
| `wasm32-wasip1` | 4 / 4 | 32 / 16 | `16` | `unsigned long` / `long` |
| `wasm32-wasip2` | 4 / 4 | 32 / 16 | `16` | `unsigned long` / `long` |
| `wasm64-unknown-unknown` | 8 / 8 | 32 / 16 | `16` | `unsigned long` / `long` |

## J.3.8 Hints

- **`register` storage-class specifier (6.7.1)**: Taking the address of a `register` object (including array-to-pointer decay) is diagnosed as a constraint violation; register placement itself is chosen by SSA promotion (`backend.SsaPromotion`) and register allocation.
- **`inline` function specifier (6.7.4)**: Linkage strictly obeys ISO C99–C23 (`inline` without `extern` emits an inline definition; `static inline` has internal linkage). Inlining is advisory and cost-modeled by `backend.SsaInline` (while `__attribute__((always_inline))` / `__attribute__((noinline))` override the heuristic).
- **Standard attributes (`[[...]]`, 6.7.12)**: `deprecated`, `fallthrough`, `maybe_unused`, `nodiscard`, `noreturn`, `_Noreturn`, `reproducible`, and `unsequenced` are recognized in C23 (`__has_c_attribute` returns `202311L`); unknown attributes are ignored with a warning.

## J.3.9 Structures, Unions, Enumerations, and Bit-Fields

- **Reading an inactive union member (6.5.2.3)**: Reinterprets the object's stored bytes as the accessed member type (standard type-punning).
- **Structure alignment, padding, and `#pragma pack` (6.7.2.1)**: Every member is placed at the next multiple of its effective alignment (`min(align, pack)` when `#pragma pack(N)` is active); trailing padding rounds total structure size up to a multiple of the structure's alignment.
- **Bit-fields (6.7.2.1)**: Unqualified `int` bit-fields are **signed** on all nine targets (`CTarget.plainIntBitFieldSigned() == true`). Bit-fields are allocated **LSB-first** (`CTarget.bitFieldLsbFirst() == true`) on all nine little-endian targets. Storage-unit packing follows `SysV / AAPCS / Wasm` on Darwin/Linux/Wasm and `MSVC x64` on Windows (different storage sizes never share a storage unit). `_Bool`, `signed`/`unsigned` standard integer types, and `_BitInt(N)` bit-fields are supported.
- **Enumerations (6.7.2.2)**: Without a C23 fixed underlying type (`enum E : T`), an enumeration selects the smallest compatible integer type (`int`, `unsigned int`, `long`, `unsigned long`, `long long`, `unsigned long long`) able to represent all its enumerators (`int` when all values fit in `int`).
- **`_Atomic` layout promotion (`c.Layout.atomicLayout`)**: Power-of-two promotion applies up to `16` bytes on native targets and `8` bytes on WebAssembly targets (shown for a 3-byte and 16-byte inner aggregate below).
- **`va_list` and `thread_local` ABI**: Queried live from `CTarget.vaListShape()`, `CTarget.vaListLayout()`, and `CTarget.tlsModel()`.

| Target Triple | Bit-Field Rule | Plain `int` BF | BF Order | `_Atomic(3B)` / `_Atomic(16B)` (size/align B) | `va_list` Shape (size/align B) | TLS Model |
| --- | --- | --- | --- | --- | --- | --- |
| `aarch64-apple-darwin` | SysV / AAPCS / Wasm | signed | LSB-first | 4 / 4 ; 16 / 16 | `char *` (8 / 8) | Mach-O TLV (`__DATA,__thread_vars`) |
| `x86_64-apple-darwin` | SysV / AAPCS / Wasm | signed | LSB-first | 4 / 4 ; 16 / 16 | `struct __va_list_tag[1]` (24 / 8) | Mach-O TLV (`__DATA,__thread_vars`) |
| `aarch64-unknown-linux-gnu` | SysV / AAPCS / Wasm | signed | LSB-first | 4 / 4 ; 16 / 16 | `struct __va_list` (32 / 8) | ELF TLS (`.tdata`/`.tbss`) |
| `x86_64-unknown-linux-gnu` | SysV / AAPCS / Wasm | signed | LSB-first | 4 / 4 ; 16 / 16 | `struct __va_list_tag[1]` (24 / 8) | ELF TLS (`.tdata`/`.tbss`) |
| `x86_64-pc-windows-msvc` | MSVC x64 | signed | LSB-first | 4 / 4 ; 16 / 16 | `char *` (8 / 8) | PE/COFF `.tls` directory |
| `wasm32-unknown-unknown` | SysV / AAPCS / Wasm | signed | LSB-first | 4 / 4 ; 16 / 1 | `void *` (4 / 4) | Wasm linear-memory TLS block |
| `wasm32-wasip1` | SysV / AAPCS / Wasm | signed | LSB-first | 4 / 4 ; 16 / 1 | `void *` (4 / 4) | Wasm linear-memory TLS block |
| `wasm32-wasip2` | SysV / AAPCS / Wasm | signed | LSB-first | 4 / 4 ; 16 / 1 | `void *` (4 / 4) | Wasm linear-memory TLS block |
| `wasm64-unknown-unknown` | SysV / AAPCS / Wasm | signed | LSB-first | 4 / 4 ; 16 / 1 | `void *` (8 / 8) | Wasm linear-memory TLS block |

## J.3.10 Qualifiers

- **`volatile` access semantics (6.7.3)**: Every evaluation of a `volatile`-qualified lvalue emits exactly one `Operation.LoadVolatile` or `Operation.StoreVolatile` of the lvalue's width and alignment. Volatile operations are never elided, merged, hoisted, sunk across other volatile/side-effecting operations, or forwarded across private/escaped stack slots (`backend.SsaMemory`, `backend.SsaInline`).
- **`restrict` (6.7.3.1)**: Qualified pointer parameters and locals follow ISO C99–C23 non-aliasing contracts; violations are undefined behavior.
- **`_Atomic` (6.7.3, 7.17)**: Scalar objects of 1, 2, 4, and 8 bytes (and 16 bytes on native 64-bit targets with double-width CAS) lower to hardware lock-free instructions with exact `memory_order` (`backend.SsaFunction.AtomicOrdering`); larger objects use a lock-table helper matching the platform `libatomic` ABI (`RT-3`).

## J.3.11 Preprocessing Directives

- **Header and `#include` search order (6.10.2)**: `#include "file"` searches the directory of the including file first, then `-iquote`, compiler-owned headers (`compiler/headers/c/`), `-I`, `-isystem`, and platform SDK include directories; `#include <file>` skips the including file's directory and `-iquote`. `#include_next` continues from the next search directory.
- **`#embed` resource resolution (6.10.3.1)**: Searches the same include paths (plus `--embed-dir` when supplied), supporting standard parameters `limit(N)`, `prefix(...)`, `suffix(...)`, and `if_empty(...)`, plus `__has_embed`.
- **Character constant values in `#if` (6.10.1)**: Evaluated with the target's `charSigned`, `wcharSigned`, and `wcharBits` from `c.Predefs.PpMode` using 64-bit `intmax_t`/`uintmax_t` in C99–C23 and target `long`/`unsigned long` in C90 (`LEG-14`).
- **`__DATE__` and `__TIME__` (6.10.9.1)**: Formatted in standard `"Mmm dd yyyy"` and `"hh:mm:ss"` form (`SOURCE_DATE_EPOCH` honored when set for reproducible builds).
- **Nesting limits (5.2.4.1)**: Dynamic heap-allocated stacks with no artificial fixed cap below ISO C23 minimum translation limits.

| Target Triple | `__INT64_TYPE__` | `__SIZE_TYPE__` | `__PTRDIFF_TYPE__` | `__WCHAR_TYPE__` | `__STDC_HOSTED__` |
| --- | --- | --- | --- | --- | --- |
| `aarch64-apple-darwin` | `long long` | `unsigned long` | `long` | `int` | `1` |
| `x86_64-apple-darwin` | `long long` | `unsigned long` | `long` | `int` | `1` |
| `aarch64-unknown-linux-gnu` | `long` | `unsigned long` | `long` | `unsigned int` | `1` |
| `x86_64-unknown-linux-gnu` | `long` | `unsigned long` | `long` | `int` | `1` |
| `x86_64-pc-windows-msvc` | `long long` | `__UINT64_TYPE__` | `__INT64_TYPE__` | `unsigned short` | `1` |
| `wasm32-unknown-unknown` | `long long` | `unsigned long` | `long` | `int` | `0` |
| `wasm32-wasip1` | `long long` | `unsigned long` | `long` | `int` | `1` |
| `wasm32-wasip2` | `long long` | `unsigned long` | `long` | `int` | `1` |
| `wasm64-unknown-unknown` | `long` | `unsigned long` | `long` | `int` | `0` |

## J.3.12 Library Functions

- **Compiler-owned headers (`c.BuiltinHeaders.BUILTIN_HEADER_NAMES`, 15 headers)**: `<stddef.h>`, `<limits.h>`, `<float.h>`, `<stdarg.h>`, `<stdint.h>`, `<stdbool.h>`, `<stdalign.h>`, `<stdnoreturn.h>`, `<iso646.h>`, `<stdatomic.h>`, `<stdbit.h>`, `<stdckdint.h>`, `<tgmath.h>`, `<fenv.h>`, `<math.h>`.
- **Hosted library delegation (`LIB-H`)**: Standard library headers outside the compiler-owned set (`<stdio.h>`, `<stdlib.h>`, `<string.h>`, `<time.h>`, `<locale.h>`, `<signal.h>`, `<setjmp.h>`, `<threads.h>`, etc.) and their implementation-defined behaviors (`malloc(0)` / `realloc(p, 0)`, text vs. binary file streams, `fopen` modes, temporary filenames, `clock()`/`time()`/`mktime()` epochs, `system()`, `getenv()`, `strerror()`) are provided by each target's platform C library.
- **Floating-point error handling (`math_errhandling`, 7.12)**: `MATH_ERREXCEPT` in freestanding fallback `<math.h>`; follows the platform `<math.h>` in hosted builds.
- **Non-local jumps (`<setjmp.h>`, `HDR-12`)**: `setjmp`, `_setjmp`, `sigsetjmp`, `__sigsetjmp`, `savectx`, `vfork`, and `getcontext` are recognized as `returns_twice` calls; values live across `setjmp` remain in dedicated stack slots. Known target gap: `setjmp` is explicitly refused on direct WebAssembly targets.
- **Annex K (`AN-K`, `__STDC_WANT_LIB_EXT1__`)**: Compiler headers `<stddef.h>` (`rsize_t`) and `<stdint.h>` (`RSIZE_MAX`) expose Annex K declarations if and only if `__STDC_WANT_LIB_EXT1__ >= 1`; `__STDC_LIB_EXT1__` and Annex K runtime functions follow the platform C library.
- **Removed pre-C23 names (`LEG-11`)**: `ATOMIC_VAR_INIT` in `<stdatomic.h>` is defined only when `!defined(__STDC_VERSION__) || __STDC_VERSION__ < 202311L`; `gets` follows mode gating (`<= C99`).

## J.3.13 Architecture

- **Scalar sizes (`c.Layout.scalarLayout`)**: `bool` = 1 B, `char` = 1 B, `short` = 2 B, `int` = 4 B, `long long` = 8 B, `float` = 4 B, `double` = 8 B across all nine triples; `long`, pointers, `long double`, and stack alignment follow the target ABI table below.
- **Byte order (`__BYTE_ORDER__`)**: Little-endian (`1234`) on all nine triples.
- **Atomic lock-free macros**: `__GCC_ATOMIC_*_LOCK_FREE == 2` (always lock-free) for `bool`, `char`, `short`, `int`, `long`, `long long`, `char8_t`, `char16_t`, `char32_t`, `wchar_t`, and pointers.

| Target Triple | Arch | OS | ABI | Object Format | Endianness | Pointer Bits | Stack Align (B) | `double` (size/align B) |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `aarch64-apple-darwin` | `aarch64` | `darwin` | `apple` | `macho` | `little` | `64` | `16` | 8 / 8 |
| `x86_64-apple-darwin` | `x86_64` | `darwin` | `apple` | `macho` | `little` | `64` | `16` | 8 / 8 |
| `aarch64-unknown-linux-gnu` | `aarch64` | `linux` | `gnu` | `elf` | `little` | `64` | `16` | 8 / 8 |
| `x86_64-unknown-linux-gnu` | `x86_64` | `linux` | `gnu` | `elf` | `little` | `64` | `16` | 8 / 8 |
| `x86_64-pc-windows-msvc` | `x86_64` | `windows` | `msvc` | `coff` | `little` | `64` | `16` | 8 / 8 |
| `wasm32-unknown-unknown` | `wasm32` | `freestanding` | `wasm` | `wasm` | `little` | `32` | `16` | 8 / 8 |
| `wasm32-wasip1` | `wasm32` | `wasi` | `wasm` | `wasm` | `little` | `32` | `16` | 8 / 8 |
| `wasm32-wasip2` | `wasm32` | `wasi` | `wasm` | `wasm` | `little` | `32` | `16` | 8 / 8 |
| `wasm64-unknown-unknown` | `wasm64` | `freestanding` | `wasm` | `wasm` | `little` | `64` | `16` | 8 / 8 |

## J.4 Locale-Specific Behavior

All locale-specific behaviors in ISO/IEC 9899:2024 Annex J.4 default to the minimal `"C"` locale at program startup and delegate non-`"C"` locales (`setlocale(category, name)`) to each target's platform C library:

- **Additional members of the source and execution character sets (5.2.1)**: UTF-8 multibyte sequences are supported in source and execution strings/comments; in the `"C"` locale, only the 7-bit ASCII basic execution character set is classified as printing/alphabetic.
- **Character classification and case mapping (`<ctype.h>`, `<wctype.h>`, 7.4, 7.30)**: `isalpha`, `islower`, `isupper`, `isprint`, `ispunct`, `isspace`, `toupper`, `tolower`, and wide equivalents follow standard ASCII rules in the `"C"` locale and platform libc locale tables when another locale is selected.
- **String collation (`strcoll`, `strxfrm`, `wcscoll`, `wcsxfrm`, 7.26.4, 7.31.4)**: Byte/code-unit order in the `"C"` locale; locale-defined collation weights under platform libc locales.
- **Numeric, monetary, and decimal-point formatting (`localeconv`, `printf`/`scanf`, `strtod`/`strtol`, 7.11, 7.23, 7.24)**: Decimal-point character is `'.'` with no thousands grouping in the `"C"` locale; platform libc locale conventions apply after `setlocale(LC_NUMERIC, ...)` / `setlocale(LC_MONETARY, ...)`.
- **Date and time formatting (`strftime`, `wcsftime`, 7.29.3.5)**: Standard `"C"` English weekday/month names and formats by default; platform libc `LC_TIME` rules apply under other locales.
- **Multibyte/wide conversions and shift states (`mblen`, `mbtowc`, `wctomb`, `mbrtowc`, `wcrtomb`, 7.24.7, 7.31.6)**: Stateless UTF-8 (or UTF-16 `wchar_t` on Windows UCRT) in UTF-8 locales; single-byte identity in the `"C"` locale.
- **Diagnostic message strings (`strerror`, `perror`, 7.26.6.2)**: Provided in English in the `"C"` locale and localized according to platform libc `LC_MESSAGES` where supported.

| Target Triple | Default Startup Locale | Locale Provider (`setlocale` / `LC_*`) |
| --- | --- | --- |
| `aarch64-apple-darwin` | `"C"` | Apple libSystem |
| `x86_64-apple-darwin` | `"C"` | Apple libSystem |
| `aarch64-unknown-linux-gnu` | `"C"` | glibc / musl |
| `x86_64-unknown-linux-gnu` | `"C"` | glibc / musl |
| `x86_64-pc-windows-msvc` | `"C"` | Microsoft UCRT |
| `wasm32-unknown-unknown` | `"C"` | Freestanding runtime (no hosted libc) |
| `wasm32-wasip1` | `"C"` | wasi-libc (WASIp1) |
| `wasm32-wasip2` | `"C"` | wasi-libc (WASIp2) |
| `wasm64-unknown-unknown` | `"C"` | Freestanding runtime (no hosted libc) |

