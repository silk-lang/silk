# Silk C23 (`silk cc`) M9 Complete Conformance Ledger Audit & Exclusions Manifest

This document records the M9 conformance sign-off audit for `silk cc` against the complete
ISO/IEC 9899:2024 (C23) coverage ledger (§9.1–§9.18), the §4.6 incremental memoization soundness
hazard suite (`SND-01`–`SND-26`), the M9 diagnostic catalog (`C0196`–`C0220`), and the explicit
§9.18 / §10.3 out-of-scope exclusions manifest.

## 1. Summary Metrics

| Metric | Observed Value | Gate Status |
| --- | --- | --- |
| §9.1–§9.18 conformance ledger coverage | **213/213 (100%)** | Enforced by `CCorpus.verifyCompleteLedgerCoverage` |
| Total `corpus/c/` conformance & soundness cases | **375** (242 accepting, 133 rejecting, 85 live `stage: "run"`) | Validated by `CCorpusCases` |
| §4.6 incremental memoization soundness hazards | **26/26 (100%)** (`SND-01`–`SND-26`) | Enforced by `verifyM2Coverage` / `verifyM3Coverage` / `verifyM4Coverage` + M8 inliner/ICF cases |
| Stable C diagnostic catalog codes | **220** (`C0001`–`C0220`) | Enforced by `c/DiagCases` |
| Compiler-owned headers & J.3/J.4 manifest | `compiler/headers/c/` + `compiler/src/c/AnnexJ.silk` | Audited per target (`x86_64`, `aarch64`, `wasm32`) |

## 2. M9 Diagnostic Catalog Additions (`C0196`–`C0220`)

Implemented in `compiler/src/c/Diag.silk` and verified by `compiler/src/c/DiagCases.silk`:

| Code | Variant | Severity | Warning Group | Clause | Ledger |
| --- | --- | --- | --- | --- | --- |
| `C0196` | `DecimalBinaryFloatMix` | Error | `none` | `6.3.1.8p1` | `TY-7` |
| `C0197` | `DecimalInvalidSpecifier` | Error | `none` | `6.7.2p2` | `TY-7` |
| `C0198` | `ImaginaryInvalidSpecifier` | Error | `none` | `G.2p1` | `TY-9` |
| `C0199` | `ImaginaryInvalidOperator` | Error | `none` | `6.5.8p2` | `TY-9` |
| `C0200` | `InterchangeFloatInvalidSpecifier` | Error | `none` | `H.2.2p1` | `TY-10` |
| `C0201` | `FeatureDisabledVla` | Error | `none` | `6.7.6.2p2` | `AN-V` |
| `C0202` | `FeatureDisabledAtomics` | Error | `none` | `6.7.2.4p1` | `AN-V` |
| `C0203` | `FeatureDisabledComplex` | Error | `none` | `6.2.5p11` | `AN-V` |
| `C0204` | `FeatureDisabledThreads` | Error | `none` | `6.7.1p1` | `AN-V` |
| `C0205` | `RemovedLibraryName` | Error | `none` | `7.33.1p1` | `LEG-11` |
| `C0206` | `AnalyzableConstraintViolation` | Error | `none` | `L.2.2p1` | `AN-L` |
| `C0207` | `WarnUninitializedRead` | Warning | `-Wuninitialized` (`-Wall`) | `I.2p1` | `AN-I` |
| `C0208` | `WarnUnusedEntity` | Warning | `-Wunused` (`-Wall`) | `I.2p1` | `AN-I` |
| `C0209` | `WarnImplicitNarrowing` | Warning | `-Wconversion` | `I.2p1` | `AN-I` |
| `C0210` | `WarnMissingReturn` | Warning | `-Wreturn-type` (default, `-Wall`) | `I.2p1` | `AN-I` |
| `C0211` | `WarnImplicitFallthrough` | Warning | `-Wimplicit-fallthrough` (`-Wextra`) | `I.2p1` | `AN-I` |
| `C0212` | `WarnDanglingElse` | Warning | `-Wdangling-else` (default, `-Wall`) | `I.2p1` | `AN-I` |
| `C0213` | `WarnShiftCountOutOfRange` | Warning | `-Wshift-count-overflow` (default, `-Wall`) | `I.2p1` | `AN-I` |
| `C0214` | `WarnDiscardedQualifiers` | Warning | `-Wincompatible-pointer-types-discards-qualifiers` (default, `-Wall`) | `I.2p1` | `AN-I` |
| `C0215` | `WarnSignCompare` | Warning | `-Wsign-compare` (`-Wextra`) | `I.2p1` | `AN-I` |
| `C0216` | `WarnUnreachableStatement` | Warning | `-Wunreachable-code` (`-Wextra`) | `I.2p1` | `AN-I` |
| `C0217` | `ObsolescentStorageClassNotFirst` | Warning | `-Wobsolescent` (`-Wextra`, `-Wpedantic`) | `6.11.5p1` | `LEG-12` |
| `C0218` | `ObsolescentDecimalDig` | Warning | `-Wobsolescent` (`-Wextra`, `-Wpedantic`) | `7.33.8p1` | `LEG-12` |
| `C0219` | `ObsolescentNoreturn` | Warning | `-Wobsolescent` (`-Wextra`, `-Wpedantic`) | `7.33.15p1` | `LEG-12` |
| `C0220` | `ObsolescentAsctimeOrCtime` | Warning | `-Wobsolescent` (`-Wextra`, `-Wpedantic`) | `7.33.16p1` | `LEG-12` |

## 3. Complete §9.1–§9.18 Conformance Ledger Audit (213/213)

### §9.1 Translation model (5.1.1) (10 items)

| ID | Owner | Specification Scope | `corpus/c/` Coverage |
| --- | --- | --- | --- |
| `TP-1` | `LEX` | Phase 1: source bytes to source character set. | `TP-1-reject-invalid-utf8`, `TP-1-utf8-and-trigraphs` |
| `TP-2` | `LEX` | Phase 2: backslash-newline splicing, including inside tokens, comments and literals. | `TP-2-line-splicing` |
| `TP-3` | `LEX` | Phase 3: preprocessing tokens and white space. | `TP-3-comments-and-max-munch`, `TP-3-reject-unterminated-comment` |
| `TP-4` | `PP` | Phase 4: directives, macro expansion, `_Pragma`, recursive `#include`, `#embed`. | `TP-4-directives-and-macros` |
| `TP-5` | `LEX` | Phase 5: source to execution character set in character constants and string literals, escape sequences included. | `TP-5-escape-sequences` |
| `TP-6` | `PAR` | Phase 6: adjacent string literal concatenation. | `TP-6-string-literal-concat-syntax` |
| `TP-7` | `PAR` `SEM` | Phase 7: preprocessing token to token conversion, syntax, semantics, translation. | `TP-7-decl-and-const-syntax`, `TP-7-reject-syntax-error` |
| `TP-8` | `LNK` | Phase 8: external references resolved, program image produced. | `TP-8-translation-and-execution` |
| `TP-9` | `DRV` | Separate translation: units compiled apart and linked later, with objects and archives from other compilers. | `TP-9-multi-tu-separate-compilation` |
| `TP-10` | `SEM` | At least one diagnostic for every unit with a syntax or constraint violation. | `TP-10-external-declarations` |

### §9.2 Environment (5.1.2, 5.2) (8 items)

| ID | Owner | Specification Scope | `corpus/c/` Coverage |
| --- | --- | --- | --- |
| `ENV-1` | `DRV` | Freestanding implementation: implementation-defined startup, freestanding headers and library subset (`HDR-*`, `LIB-F... | `ENV-1-freestanding-hosted-macro` |
| `ENV-2` | `LOW` | Hosted `main`: `int main(void)`, `int main(int, char *[])`, equivalent spellings, documented extra forms. | `ENV-2-main-implicit-return-zero` |
| `ENV-3` | `BE` | Program execution: as-if rule, sequence points, observable behaviour. | `ENV-3-volatile-access-preserved` |
| `ENV-4` | `BE` | Signals: `volatile sig_atomic_t` and lock-free atomics are safe in handlers. | `ENV-4-signal-handler-sig-atomic-and-lockfree` |
| `ENV-5` | `BE` | Multi-threaded executions and data races (5.1.2.4): no optimization invents a write to a location the source did not ... | `ENV-5-bitfield-zero-width-split` |
| `ENV-6` | `LEX` | Character sets: basic source and execution sets, with `@`, `$` and `` ` `` (C23). | `ENV-6-basic-charset` |
| `ENV-7` | `DRV` | Translation limits (5.2.4.1): no fixed tables. | `ENV-7-translation-limits-10x` |
| `ENV-8` | `HDR` | Numerical limits: every `<limits.h>` and `<float.h>` macro per target (`HDR-2`, `HDR-3`). Two's complement only. | `ENV-8-target-limits-and-float-chars` |

### §9.3 Lexical elements (6.4) (16 items)

| ID | Owner | Specification Scope | `corpus/c/` Coverage |
| --- | --- | --- | --- |
| `LEX-1` | — | Keywords: `alignas alignof auto bool break case char const constexpr continue default do double else enum extern fals... | `LEX-1-reject-bad-ucn`, `LEX-1-ucn-identifiers` |
| `LEX-2` | — | Alternative spellings: `_Alignas _Alignof _Bool _Static_assert _Thread_local`. | `LEX-2-uax31-nfc-identifiers` |
| `LEX-3` | — | Identifiers: UAX #31 `XID_Start` and `XID_Continue`, normalization form C required, universal character names `\uXXXX... | `LEX-3-c23-keywords-by-mode` |
| `LEX-4` | — | Predefined identifier `__func__` (`static const char[]`, per function). | `LEX-4-pp-number-general` |
| `LEX-5` | — | Integer constants: decimal, octal, hexadecimal, binary `0b`/`0B`. | `LEX-5-integer-literals` |
| `LEX-6` | — | Floating constants: decimal and hexadecimal (`p` exponent), suffixes `f`, `l`, `df`, `dd`, `dl`, Annex H suffixes (`f... | `LEX-6-float-literals` |
| `LEX-7` | — | Enumeration constants. Predefined constants `false`, `true`, `nullptr`. | `LEX-7-digit-separators`, `LEX-7-reject-adjacent-sep` |
| `LEX-8` | — | Character constants: plain, `L`, `u8`, `u`, `U`. | `LEX-8-char-literals`, `LEX-8-reject-empty-char` |
| `LEX-9` | — | Escape sequences: `\' \" \? \\ \a \b \f \n \r \t \v`, octal (1–3 digits), hexadecimal (unbounded digits, range-checke... | `LEX-9-utf8-char-literal` |
| `LEX-10` | — | String literals: plain, `u8` (`char8_t[]`), `u`, `U`, `L`. | `LEX-10-escape-sequences` |
| `LEX-11` | — | Punctuators: `[ ] ( ) { } . -> ++ -- & * + - ~ ! / % << >> < > <= >= == != ^ \| && \|\| ? : :: ; ... | `LEX-11-string-literals` |
| `LEX-12` | — | Digraphs: `<: :> <% %> %: %:%:`, spelled as written when stringized. | `LEX-12-reject-incompatible-prefixes`, `LEX-12-string-concatenation` |
| `LEX-13` | — | Header names `<h-chars>` and `"q-chars"`, recognized only after `#include`, `#embed`, `__has_include`, `__has_embed`. | `LEX-13-punctuators-and-digraphs` |
| `LEX-14` | — | Preprocessing numbers, including `e+ e- p+ P-` signs, `.`, digit separators. | `LEX-14-header-names` |
| `LEX-15` | — | Comments: `/* */` does not nest, `//` to end of line, neither starts inside a literal. | `LEX-15-non-whitespace-pp-tokens` |
| `LEX-16` | — | Maximal munch, with the header-name and `x+++++y` cases. | `LEX-16-comments-separation` |

### §9.4 Preprocessing (6.10) (19 items)

| ID | Owner | Specification Scope | `corpus/c/` Coverage |
| --- | --- | --- | --- |
| `PP-1` | — | Directive recognition: `#` first on a line after white space, null directive `#`, non-directive lines, no directive p... | `PP-1-directives-and-null` |
| `PP-2` | — | Conditional inclusion: `#if #ifdef #ifndef #elif #elifdef #elifndef #else #endif`. Skipped groups are only tokenized. | `PP-2-conditionals-elifdef`, `PP-2-reject-unmatched-endif` |
| `PP-3` | — | `#if` expressions: `intmax_t` and `uintmax_t` arithmetic, `defined X` and `defined(X)`, remaining identifiers are 0, ... | `PP-3-pp-expr-eval`, `PP-3-reject-div-by-zero` |
| `PP-4` | — | `__has_include`, `__has_embed` (with parameters, yielding the three `__STDC_EMBED_*__` values), `__has_c_attribute` (... | `PP-4-has-include-and-embed` |
| `PP-5` | — | `#include <h>`, `#include "q"`, and the macro-expanded form. | `PP-5-include-search-and-computed`, `PP-5-reject-missing-include` |
| `PP-6` | — | `#embed` with `limit`, `prefix`, `suffix`, `if_empty` and their double-underscore spellings. | `PP-6-embed-basic-and-params` |
| `PP-7` | — | Object-like macros: definition, identical-redefinition rule, white-space rule. | `PP-7-conditional-skipping` |
| `PP-8` | — | Function-like macros: argument collection across lines and nested parentheses, empty arguments, full argument pre-exp... | `PP-8-macro-define-undef`, `PP-8-reject-dup-param` |
| `PP-9` | — | `#` stringizing (spacing and escaping rules) and `##` pasting (invalid result diagnosed, placemarkers, order unspecif... | `PP-9-macro-expansion-blue-paint` |
| `PP-10` | — | Variadic macros: `...`, `__VA_ARGS__`, `__VA_OPT__( )` with its pasting and stringizing rules. | `PP-10-stringize` |
| `PP-11` | — | Rescanning: no recursive replacement of a macro being replaced, painted tokens stay painted, a function-like name not... | `PP-11-reject-paste-boundary`, `PP-11-token-paste` |
| `PP-12` | — | `#undef`. `defined`, `__has_include`, `__has_embed`, `__has_c_attribute` and the predefined macro names may not be de... | `PP-12-variadic-va-opt` |
| `PP-13` | — | `#line digits` and `#line digits "file"`, macro-expanded form, range constraint. | `PP-13-line-directive` |
| `PP-14` | — | `#error` and `#warning`. | `PP-14-reject-error`, `PP-14-warning-directive` |
| `PP-15` | — | `#pragma`: unknown pragmas ignored with an optional warning. | `PP-15-predefined-macros-modes` |
| `PP-16` | — | `_Pragma("...")` destringized and executed as a pragma. | `PP-16-pragma-operator` |
| `PP-17` | — | Mandatory macros: `__DATE__ __FILE__ __LINE__ __STDC__ __STDC_EMBED_NOT_FOUND__ __STDC_EMBED_FOUND__ __STDC_EMBED_EMP... | `PP-17-pragma-passthrough` |
| `PP-18` | — | Environment macros: `__STDC_ISO_10646__ __STDC_MB_MIGHT_NEQ_WC__`. | `PP-18-pragma-stdc` |
| `PP-19` | — | Conditional feature macros: `__STDC_ANALYZABLE__ __STDC_IEC_60559_BFP__ __STDC_IEC_559__ __STDC_IEC_60559_DFP__ __STD... | `PP-19-dependency-generation` |

### §9.5 Concepts (6.2) (8 items)

| ID | Owner | Specification Scope | `corpus/c/` Coverage |
| --- | --- | --- | --- |
| `CON-1` | `SEM` | Scopes: file, function (labels), block, function prototype. | `CON-1-file-and-proto-scope`, `CON-1-reject-auto-self-ref`, `CON-1-reject-undeclared-ident` |
| `CON-2` | `SEM` | Linkage: external, internal, none. `extern` after `static`, block-scope `extern`, conflicting linkage diagnosed. | `CON-2-linkage-extern-after-static`, `CON-2-reject-conflicting-linkage` |
| `CON-3` | `SEM` | Name spaces: labels, tags, members per structure or union, ordinary identifiers, attribute names and prefixes. | `CON-3-reject-redecl-different-kind`, `CON-3-reject-tag-kind-mismatch`, `CON-3-separate-namespaces` |
| `CON-4` | `LOW` | Storage durations: static, thread, automatic, allocated. | `CON-4-storage-durations` |
| `CON-5` | `SEM` | Compatible and composite types across declarations and units, with the C23 tag rule: same-tag, same-content structure... | `CON-5-c23-compatible-tag-redef`, `CON-5-reject-incompatible-tag-redef` |
| `CON-6` | `ABI` | Representation: object representations, padding bits and bytes, non-value representations, pointer representation and... | `CON-6-object-representation`, `CON-6-reject-incomplete-object` |
| `CON-7` | `BE` | Effective type and the aliasing rules of 6.5: character types alias everything, union members read through the union ... | `CON-7-alignment-and-union-repr` |
| `CON-8` | `ABI` | Alignment: fundamental and extended alignments, `max_align_t`, over-aligned objects of every storage duration. | `CON-8-alignment-and-alignof` |

### §9.6 Types (6.2.5, 6.7.2, 6.7.3) (24 items)

| ID | Owner | Specification Scope | `corpus/c/` Coverage |
| --- | --- | --- | --- |
| `TY-1` | — | `bool`: values 0 and 1, conversion to `bool` compares against zero. | `TY-1-bool-type` |
| `TY-2` | — | `char`, `signed char`, `unsigned char`: three distinct types, `char` signedness per target and documented. | `TY-2-char-three-distinct-types` |
| `TY-3` | — | Standard integers: `short`, `int`, `long`, `long long`, signed and unsigned, every permitted specifier ordering (`lon... | `TY-3-standard-integer-specifiers` |
| `TY-4` | — | `_BitInt(N)` and `unsigned _BitInt(N)` for 1 ≤ N ≤ `BITINT_MAXWIDTH` (unsigned from 1, signed from 2): arithmetic at ... | `TY-4-bitint-up-to-128`, `TY-4-bitint-wide`, `TY-4-reject-signed-bitint-width-1`, `TY-4-reject-unsigned-bitint-width-0` |
| `TY-5` | — | Extended integer types, documented (`__int128` where the target ABI defines it). | `TY-5-extended-int128` |
| `TY-6` | — | `float`, `double`, `long double` in each target's format (binary64, x87 extended, binary128). | `TY-6-long-double-arith-and-casts`, `TY-6-real-floating-types` |
| `TY-7` | — | `_Decimal32`, `_Decimal64`, `_Decimal128`: constants, arithmetic with the preferred quantum exponent preserved at run... | `TY-7-decimal-quantum`, `TY-7-reject-complex-decimal`, `TY-7-reject-decimal-binary-mix` |
| `TY-8` | — | `float _Complex`, `double _Complex`, `long double _Complex`: layout as two-element arrays, arithmetic, conversions, `... | `TY-8-complex-layout-and-arith`, `TY-8-reject-complex-inc-dec`, `TY-8-reject-complex-relational` |
| `TY-9` | — | `_Imaginary` types (Annex G, optional). Implemented in full, or the keyword is rejected with a diagnostic and this bo... | `TY-9-imaginary-arith`, `TY-9-reject-imaginary-relational` |
| `TY-10` | — | Annex H types: `_Float16 _Float32 _Float64 _Float128 _Float32x _Float64x _Float128x _Decimal64x _Decimal128x` where t... | `TY-10-interchange-extended-floats` |
| `TY-11` | — | `void`, and `void` as an incomplete type that cannot be completed. | `TY-11-reject-void-object`, `TY-11-void-incomplete` |
| `TY-12` | — | Enumerations: without a fixed type (compatible type chosen per the C23 rules, enumerators may exceed `int`), with a f... | `TY-12-enum-fixed-underlying-and-wide`, `TY-12-reject-enum-forward-without-underlying`, `TY-12-reject-enum-invalid-underlying`, `TY-12-reject-enum-value-out-of-range` |
| `TY-13` | — | Structures and unions: members, nested and incomplete types, self-reference through pointers, anonymous structures an... | `TY-13-reject-duplicate-member`, `TY-13-reject-empty-struct`, `TY-13-reject-member-function-type`, `TY-13-reject-member-incomplete-type`, `TY-13-struct-union-and-anonymous` |
| `TY-14` | — | Bit-fields: `bool`, `int` (signedness documented), `signed`, `unsigned`, `_BitInt`, documented other types, unnamed, ... | `TY-14-bitfields-valid`, `TY-14-reject-bitfield-address-of`, `TY-14-reject-bitfield-invalid-type`, `TY-14-reject-bitfield-sizeof`, `TY-14-reject-bitfield-width-too-wide`, `TY-14-reject-named-zero-width-bitfield` |
| `TY-15` | — | Flexible array members: `sizeof`, assignment, initialization and nesting constraints. | `TY-15-flexible-array-member`, `TY-15-reject-fam-alone`, `TY-15-reject-fam-in-union`, `TY-15-reject-fam-not-last` |
| `TY-16` | — | Arrays: complete, incomplete, completed by a later declaration or an initializer, multidimensional, element-type cons... | `TY-16-arrays-complete-and-multidim`, `TY-16-reject-array-of-functions`, `TY-16-reject-array-of-incomplete`, `TY-16-reject-negative-size-array`, `TY-16-reject-zero-size-array` |
| `TY-17` | — | Variably modified types, mandatory in C23: no variably modified type at file scope, no VLA object with static or thre... | `TY-17-reject-file-scope-vm-type`, `TY-17-reject-static-vla`, `TY-17-reject-vla-star-outside-proto`, `TY-17-vla-star-in-prototype` |
| `TY-18` | — | Pointers to object, incomplete and function types. `nullptr_t`. | `TY-18-pointers-and-nullptr-t` |
| `TY-19` | — | Function types: prototype, variadic, `()` meaning `(void)`, return-type constraints, parameter adjustment of array an... | `TY-19-function-types-and-c23-empty-params`, `TY-19-reject-function-returning-array`, `TY-19-reject-function-returning-function`, `TY-19-reject-void-param-not-alone` |
| `TY-20` | — | Atomic types: `_Atomic(T)` specifier and `_Atomic` qualifier, their constraints, size and alignment that may differ f... | `TY-20-atomic-types`, `TY-20-reject-atomic-array`, `TY-20-reject-atomic-qualified` |
| `TY-21` | — | Qualifiers: `const`, `volatile`, `restrict` (pointers to object types only; the formal definition of 6.7.3.1 permits ... | `TY-21-qualifiers-and-c23-array-qual`, `TY-21-reject-dup-qual-c90`, `TY-21-reject-restrict-fn-pointer`, `TY-21-reject-restrict-non-pointer` |
| `TY-22` | — | `typeof(expr \| type)` and `typeof_unqual`, with VM operands evaluated. | `TY-22-reject-typeof-bitfield`, `TY-22-typeof-and-typeof-unqual` |
| `TY-23` | — | `typedef` names, redefinition to the same type, VM typedefs at block scope only. | `TY-23-reject-typedef-different-type`, `TY-23-reject-typedef-redef-c99`, `TY-23-typedef-same-type-redef` |
| `TY-24` | — | `char8_t`, `char16_t`, `char32_t`, `wchar_t`, `wint_t`, `size_t`, `ptrdiff_t`, `intmax_t`, `max_align_t` chosen per t... | `TY-24-target-typedef-sizes` |

### §9.7 Conversions (6.3) (11 items)

| ID | Owner | Specification Scope | `corpus/c/` Coverage |
| --- | --- | --- | --- |
| `CV-1` | — | Integer conversion rank, integer promotions (bit-fields and `_BitInt` rules included). | `CV-1-integer-promotions-and-bitint` |
| `CV-2` | — | Conversion to `bool`. Signed and unsigned integer conversions (modular, and implementation-defined result or signal f... | `CV-2-bool-and-unsigned-conversions` |
| `CV-3` | — | Real floating to integer (truncation, undefined out of range) and integer to real floating (rounding per mode). | `CV-3-float-int-conversions` |
| `CV-4` | — | Real floating conversions: exact widening, narrowing rounded, excess precision removed by cast and assignment. | `CV-4-real-floating-conversions` |
| `CV-5` | — | Decimal floating conversions with integers, binary floating and each other. | `CV-5-decimal-conversions` |
| `CV-6` | — | Complex conversions: complex to complex, real to complex, complex to real. | `CV-6-complex-real-bool-conversions` |
| `CV-7` | — | Usual arithmetic conversions, with the decimal, complex and `_BitInt` branches and the enumeration rule. | `CV-7-reject-invalid-arithmetic-operands`, `CV-7-usual-arithmetic-conversions` |
| `CV-8` | — | Lvalue conversion (qualifiers and atomicity dropped), array to pointer, function to pointer, and their exceptions (`s... | `CV-8-lvalue-decay-and-generic`, `CV-8-reject-generic-dup-assoc`, `CV-8-reject-generic-no-match`, `CV-8-reject-sizeof-incomplete` |
| `CV-9` | — | `void` expressions. Pointer to and from `void *`. Qualification conversions. | `CV-9-reject-cast-to-struct`, `CV-9-reject-incompatible-ptr-init`, `CV-9-void-pointer-and-qual-conversion` |
| `CV-10` | — | Null pointer constants: integer constant expression 0, such cast to `void *`, `nullptr`. | `CV-10-nullptr-conversions`, `CV-10-reject-nullptr-to-int` |
| `CV-11` | — | Pointer to integer and back (`intptr_t` round trip), object pointer to object pointer (alignment), function pointer t... | `CV-11-pointer-casts`, `CV-11-reject-float-pointer-cast` |

### §9.8 Expressions (6.5) (21 items)

| ID | Owner | Specification Scope | `corpus/c/` Coverage |
| --- | --- | --- | --- |
| `EX-1` | — | Primary: identifiers (lvalue or function designator), constants, string literals, parenthesized expressions. | `EX-1-primary-expressions` |
| `EX-2` | — | `_Generic`: controlling expression unevaluated, with lvalue conversion and array and function decay applied to its ty... | `EX-2-postfix-subscript-call-member` |
| `EX-3` | — | Subscript `a[i]` and `i[a]`. | `EX-3-compound-literals-runtime` |
| `EX-4` | — | Function calls: prototype conversions, default argument promotions for the variadic tail, argument count constraints,... | `EX-4-unary-operators` |
| `EX-5` | — | Member access `.` and `->`, qualifier propagation, common initial sequence rule for unions, access to a member of an ... | `EX-5-sizeof-alignof-vla` |
| `EX-6` | — | Postfix and prefix `++` `--` on real, pointer, `bool` and atomic operands. Complex operands rejected. | `EX-6-cast-conversions` |
| `EX-7` | — | Compound literals: block and file scope, lifetime, const-qualified literals may share storage. | `EX-7-multiplicative-ops` |
| `EX-8` | — | Unary `&` (not on bit-fields or `register` objects, `&*p` and `&a[i]` not evaluated), `*`, `+`, `-`, `~`, `!`. | `EX-8-additive-and-pointer-arith` |
| `EX-9` | — | `sizeof` (expression and type, VLA operands evaluated, result `size_t`) and `alignof` (type only, standard form). | `EX-9-shift-operators` |
| `EX-10` | — | Casts: scalar and `void` only, no cast to array, structure or union, the pointer–floating constraint, the `nullptr_t`... | `EX-10-relational-operators` |
| `EX-11` | — | `*`, `/`, `%` with truncation toward zero and `(a/b)*b + a%b == a`. | `EX-11-equality-operators` |
| `EX-12` | — | `+`, `-`: arithmetic, pointer plus integer, pointer difference (`ptrdiff_t`), one-past-the-end rule. | `EX-12-bitwise-and-xor-or` |
| `EX-13` | — | `<<`, `>>`: promoted left operand type, undefined cases, arithmetic right shift of negative values documented. | `EX-13-logical-short-circuit` |
| `EX-14` | — | `<`, `>`, `<=`, `>=` on real and pointer operands. | `EX-14-conditional-operator` |
| `EX-15` | — | `&`, `^`, `\|`. `&&`, `\|\|` with short circuit and a sequence point. | `EX-15-assignment-and-compound-assign` |
| `EX-16` | — | Conditional `?:` with every result-type case: arithmetic, structure or union, `void`, pointers with composite type an... | `EX-16-comma-operator` |
| `EX-17` | — | Simple assignment and its constraint table. | `EX-17-bitfield-load-store` |
| `EX-18` | — | Atomic operands: read-modify-write compound assignment and increment as `seq_cst` compare-exchange loops, with the fl... | `EX-18-atomic-ops-cas-and-compound`, `EX-18-reject-atomic-bitfield`, `EX-18-reject-atomic-member-access` |
| `EX-19` | — | Comma operator. | `EX-19-float-arithmetic-and-compare` |
| `EX-20` | — | Sequencing: unsequenced side effects on one scalar are undefined and warned where detectable. | `EX-20-function-pointers-and-indirect-call` |
| `EX-21` | — | Floating expression evaluation: `FLT_EVAL_METHOD`, contraction only under `FP_CONTRACT ON`, no reassociation, excepti... | `EX-21-fp-contract-and-fenv` |

### §9.9 Constant expressions (6.6) (6 items)

| ID | Owner | Specification Scope | `corpus/c/` Coverage |
| --- | --- | --- | --- |
| `CE-1` | — | Integer constant expressions, with the operand restrictions and the unevaluated operand exemption. | `CE-1-integer-constant-expr`, `CE-1-reject-div-by-zero`, `CE-1-reject-non-ice-enum` |
| `CE-2` | — | Arithmetic constant expressions, evaluated with target arithmetic and in the translation-time rounding mode (`FENV_RO... | `CE-2-arithmetic-constant-expr` |
| `CE-3` | — | Address constants: static objects, functions, `&a[i]`, `&s.m`, casts, plus or minus an integer constant. | `CE-3-address-constants` |
| `CE-4` | — | Null pointer constants and named constants: `constexpr` objects, and member access with `.` applied to a named consta... | `CE-4-constexpr-named-constants`, `CE-4-reject-constexpr-array-subscript`, `CE-4-reject-constexpr-nonactive-union` |
| `CE-5` | — | Structure, union and compound literal constants for `constexpr` initializers. | `CE-5-constexpr-struct-and-compound-lit` |
| `CE-6` | — | Documented additional constant expression forms, kept to what platform headers need. | `CE-6-offsetof-style-const-expr` |

### §9.10 Declarations (6.7) (12 items)

| ID | Owner | Specification Scope | `corpus/c/` Coverage |
| --- | --- | --- | --- |
| `DE-1` | — | Declaration forms: declaration specifiers with init-declarators, attribute declarations, static assertions. | `DE-1-declaration-forms`, `DE-1-reject-empty-decl` |
| `DE-2` | — | Storage-class specifiers: `auto`, `constexpr`, `extern`, `register`, `static`, `thread_local`, `typedef`, and the per... | `DE-2-reject-block-extern-init`, `DE-2-reject-conflicting-storage-class`, `DE-2-reject-register-at-file-scope`, `DE-2-storage-classes` |
| `DE-3` | — | `auto` type inference for object definitions (single declarator, plain identifier, initializer required), and `auto` ... | `DE-3-auto-inference`, `DE-3-reject-auto-no-init` |
| `DE-4` | — | `constexpr` objects: implicitly `const`, constant initializer representable exactly, no pointers except null, no atom... | `DE-4-constexpr-objects`, `DE-4-reject-constexpr-no-init`, `DE-4-reject-constexpr-not-representable`, `DE-4-reject-constexpr-volatile` |
| `DE-5` | — | Type specifier multisets of 6.7.2, one row per permitted combination, every other combination rejected. | `DE-5-reject-invalid-type-specifier-combo`, `DE-5-type-specifier-multisets` |
| `DE-6` | — | Structure, union and enumeration specifiers, tag declarations, forward references, the `struct T;` shadowing form. | `DE-6-tag-forward-and-def` |
| `DE-7` | — | Function specifiers: `inline` (inline definition, external definition, the `extern inline` and `static inline` cases,... | `DE-7-inline-and-noreturn`, `DE-7-reject-inline-on-main`, `DE-7-reject-inline-on-var` |
| `DE-8` | — | Alignment specifier: `alignas(type)`, `alignas(constant)`, `alignas(0)` ignored, strictest wins, agreement across dec... | `DE-8-alignas-valid`, `DE-8-reject-alignas-disagreement`, `DE-8-reject-alignas-non-pow2`, `DE-8-reject-alignas-on-typedef`, `DE-8-reject-alignas-weaker` |
| `DE-9` | — | Declarators: pointer (with qualifiers), array (`[]`, `[n]`, `[*]`, `[static n]`, qualifiers inside parameter brackets... | `DE-9-declarators-complex`, `DE-9-reject-array-static-non-param` |
| `DE-10` | — | Type names and abstract declarators. | `DE-10-abstract-declarators` |
| `DE-11` | — | `static_assert(constant, string)` and `static_assert(constant)`, at file, block and member scope. | `DE-11-reject-static-assert-failed`, `DE-11-static-assert-file-and-member` |
| `DE-12` | — | Redeclaration rules: compatible types, composite type formation, tentative definitions, one external definition. | `DE-12-compatible-redecl-and-tentative`, `DE-12-reject-dup-external-def`, `DE-12-reject-incompatible-redecl` |

### §9.11 Initialization (6.7.10) (8 items)

| ID | Owner | Specification Scope | `corpus/c/` Coverage |
| --- | --- | --- | --- |
| `IN-1` | — | Scalar initializers, optionally braced. Structure and union objects initialized from an expression of compatible type. | `IN-1-reject-scalar-excess`, `IN-1-reject-typedef-init`, `IN-1-scalar-and-braced-init` |
| `IN-2` | — | Aggregate and union initializer lists with brace elision. | `IN-2-aggregate-brace-elision`, `IN-2-reject-aggregate-excess` |
| `IN-3` | — | Designators `[constant]` and `.member`, chained, out of order, overriding earlier initializers for the same subobject. | `IN-3-designated-initializers`, `IN-3-reject-invalid-designator` |
| `IN-4` | — | Arrays initialized from string literals, with the no-room-for-null case: any character type array from a plain or `u8... | `IN-4-reject-incompatible-string-init`, `IN-4-reject-string-init-too-long`, `IN-4-string-literal-array-init` |
| `IN-5` | — | Empty initializer `{}` for any object, VLAs included. | `IN-5-empty-initializer-c23`, `IN-5-reject-empty-init-c17`, `IN-5-reject-vla-nonempty-init` |
| `IN-6` | — | Default initialization: static and thread storage zeroed including padding rules, unnamed members skipped, the remain... | `IN-6-default-zero-init` |
| `IN-7` | — | Static and thread storage initializers are constant expressions or string literals. | `IN-7-reject-nonconst-static-init`, `IN-7-static-const-init-and-size` |
| `IN-8` | — | Initializer evaluation order: indeterminately sequenced, each a full expression. | `IN-8-initializer-full-exprs` |

### §9.12 Statements (6.8) (7 items)

| ID | Owner | Specification Scope | `corpus/c/` Coverage |
| --- | --- | --- | --- |
| `ST-1` | — | Labels on statements, before declarations, and before `}` (C23). Function scope. Duplicate and unused labels. | `ST-1-labels-before-decl-and-brace`, `ST-1-reject-case-outside-switch`, `ST-1-reject-duplicate-case`, `ST-1-reject-duplicate-label`, `ST-1-reject-multiple-default` |
| `ST-2` | — | `case` (integer constant expression converted to the promoted controlling type, no duplicates) and `default`, anywher... | `ST-2-compound-block-scoping` |
| `ST-3` | — | Compound statements, block scope for every selection and iteration statement and each of its substatements. | `ST-3-expr-and-null-statements` |
| `ST-4` | — | Expression statements, null statements, attribute declarations as statements. | `ST-4-reject-switch-non-integer`, `ST-4-switch-and-duffs-device` |
| `ST-5` | — | `if`, `if else` with the dangling-else rule. `switch` with integer promotion. | `ST-5-reject-for-decl-static`, `ST-5-while-do-for-loops` |
| `ST-6` | — | `while`, `do while`, `for` with expression or declaration first clause (the declaration may declare only objects, wit... | `ST-6-jumps-goto-break-continue-return`, `ST-6-reject-break-outside-loop`, `ST-6-reject-continue-outside-loop`, `ST-6-reject-goto-into-vla`, `ST-6-reject-nonvoid-returns-empty`, `ST-6-reject-undeclared-label`, `ST-6-reject-void-returns-value` |
| `ST-7` | — | `goto` (not into the scope of a VM declaration), `continue`, `break`, `return` with and without a value, conversion t... | `ST-7-attribute-statement` |

### §9.13 External definitions and linkage (6.9) (5 items)

| ID | Owner | Specification Scope | `corpus/c/` Coverage |
| --- | --- | --- | --- |
| `XD-1` | — | Function definitions: parameter storage, `__func__`, `main`, return without a value whose result is used. | `XD-1-func-def-vm-param-eval`, `XD-1-reject-undef-internal` |
| `XD-2` | — | External object definitions and tentative definitions, including the incomplete array and internal-linkage constraints. | `XD-2-inline-vs-extern-def`, `XD-2-reject-extern-inline-internal-ref` |
| `XD-3` | — | Exactly one external definition of each external-linkage identifier used in an evaluated expression. | `XD-3-tentative-definition-zerofill` |
| `XD-4` | — | Thread-local objects at file and block scope, with the target's TLS model. | `XD-4-internal-linkage-static-funcs` |
| `XD-5` | — | Inline function emission rules across units, matched to what the linker merges. | `XD-5-reconcile-block-extern-and-file` |

### §9.14 Attributes (6.7.13) (8 items)

| ID | Owner | Specification Scope | `corpus/c/` Coverage |
| --- | --- | --- | --- |
| `AT-1` | — | Syntax `[[ ]]`: attribute lists, `prefix::name`, balanced argument token sequences, every appertainment position (dec... | `AT-1-attribute-positions`, `AT-1-reject-invalid-appertainment`, `AT-1-reject-invalid-attr-args` |
| `AT-2` | — | `[[deprecated]]` and `[[deprecated("reason")]]`. | `AT-2-deprecated-attribute` |
| `AT-3` | — | `[[fallthrough]]` with its placement constraint. | `AT-3-fallthrough-valid`, `AT-3-reject-fallthrough-placement` |
| `AT-4` | — | `[[maybe_unused]]`. | `AT-4-maybe-unused-attribute` |
| `AT-5` | — | `[[nodiscard]]` and `[[nodiscard("reason")]]`. | `AT-5-nodiscard-attribute` |
| `AT-6` | — | `[[noreturn]]` and `[[_Noreturn]]`. | `AT-6-noreturn-attribute` |
| `AT-7` | — | `[[unsequenced]]` and `[[reproducible]]`: they appertain to function types, with the compatibility and conversion rul... | `AT-7-unsequenced-and-reproducible` |
| `AT-8` | — | Double-underscore spellings (`[[__deprecated__]]`). Unknown attributes ignored with a warning. | `AT-8-dunder-and-unknown-attributes` |

### §9.15 Library the compiler owns (24 items)

| ID | Owner | Specification Scope | `corpus/c/` Coverage |
| --- | --- | --- | --- |
| `HDR-1` | — | `<stddef.h>`: `ptrdiff_t size_t max_align_t wchar_t nullptr_t NULL offsetof unreachable`. | `HDR-1-stddef-freestanding` |
| `HDR-2` | — | `<limits.h>`: `CHAR_BIT`, `MB_LEN_MAX`, every `*_MIN`, `*_MAX`, `*_WIDTH`, `BOOL_WIDTH`, `BITINT_MAXWIDTH`. | `HDR-2-limits-freestanding` |
| `HDR-3` | — | `<float.h>`: `FLT_ROUNDS FLT_EVAL_METHOD FLT_RADIX DECIMAL_DIG`, the `FLT_`, `DBL_`, `LDBL_` families (`MANT_DIG DIG ... | `HDR-3-float-freestanding` |
| `HDR-4` | — | `<stdarg.h>`: `va_list`, `va_start` (the `va_list` alone, or with further arguments that are accepted and not evaluat... | `HDR-4-stdarg-variadic-runtime` |
| `HDR-5` | — | `<stdint.h>`: exact, least, fast, pointer and maximum width types, their limits, `*_WIDTH`, constant macros, and the ... | `HDR-5-stdint-freestanding` |
| `HDR-6` | — | `<stdbool.h>` (`__bool_true_false_are_defined`), `<stdalign.h>` (`__alignas_is_defined`, `__alignof_is_defined` throu... | `HDR-6-stdbool-stdalign-iso646` |
| `HDR-7` | — | `<stdatomic.h>`: `atomic_flag`, `ATOMIC_FLAG_INIT`, `memory_order`, the atomic typedefs, lock-free macros, `atomic_in... | `HDR-7-stdatomic-header-ops` |
| `HDR-8` | — | `<stdbit.h>`: endianness macros, and `leading_zeros leading_ones trailing_zeros trailing_ones first_leading_zero firs... | `HDR-8-stdbit-header-ops` |
| `HDR-9` | — | `<stdckdint.h>`: `ckd_add ckd_sub ckd_mul`. | `HDR-9-stdckdint-checked-arith` |
| `HDR-10` | — | `<tgmath.h>`: every type-generic macro, over real, complex and decimal types. | `HDR-10-tgmath-real-and-complex` |
| `HDR-11` | — | `<fenv.h>` and `<math.h>` compiler side: `fenv_t fexcept_t femode_t`, `FE_*` macros, `FLT_EVAL_METHOD`-dependent `flo... | `HDR-11-fenv-and-math-classify` |
| `HDR-12` | — | `<setjmp.h>` compiler side: calls to `setjmp` treated as returning twice, the restricted contexts of 7.13.2.1, and th... | `HDR-12-setjmp-longjmp-volatile-live`, `HDR-12-setjmp-returns-twice-decl` |
| `HDR-13` | — | Header version macros `__STDC_VERSION_<NAME>_H__` for each header we ship, and the want-macros `__STDC_WANT_LIB_EXT1_... | `HDR-13-header-version-and-want-macros` |
| `LIB-1` | — | Reserved library names: a call may be expanded inline or replaced when the semantics hold, never under `-ffreestandin... | `LIB-1-freestanding-reserved-names` |
| `LIB-3` | — | `assert` and `static_assert` interplay, `NDEBUG` re-inclusion. | `LIB-3-assert-static-assert-ndebug-reinclusion` |
| `LIB-4` | — | `<threads.h>` and `thread_local` interplay: TLS destructors and `tss_t` come from the platform library, thread storag... | `LIB-4-thread-local-with-pthreads` |
| `LIB-5` | — | `<complex.h>` operators and `CMPLX`, `I`, `_Complex_I`, with Annex G multiply and divide when claimed and `CX_LIMITED... | `LIB-5-complex-cmplx-cx-limited-range` |
| `LIB-6` | — | Qualifier-preserving generic library functions (`memchr strchr strpbrk strrchr strstr bsearch` and the wide forms): t... | `LIB-6-qualifier-preserving-generic-string` |
| `LIB-F` | — | Freestanding library subset of C23 clause 4: the headers above plus the required parts of `<string.h>`, `<stdlib.h>`,... | `LIB-F-freestanding-string-stdlib-subset` |
| `RT-1` | — | Integer helpers: 128-bit and `_BitInt` multiply, divide, remainder, shifts, conversions to and from floating. | `RT-1-int128-and-bitint-runtime` |
| `RT-2` | — | Floating helpers: soft arithmetic, comparison and conversion for `binary16`, `binary128` and the x87 extended format,... | `RT-2-complex-annex-g-and-fp16` |
| `RT-3` | — | Atomics for objects with no lock-free form (lock table), matching the platform `libatomic` ABI. | `RT-3-non-lockfree-atomic-struct` |
| `RT-4` | — | Startup objects and stack probing where the target expects the compiler to supply them. | `RT-4-startup-and-stack-probe` |
| `LIB-H` | — | For each supported C library (glibc, musl, Apple libSystem, UCRT, wasi-libc): every C23 header above that the library... | `LIB-H-hosted-headers-smoke` |

### §9.16 Conditional features and annexes (9 items)

| ID | Owner | Specification Scope | `corpus/c/` Coverage |
| --- | --- | --- | --- |
| `AN-F` | — | Annex F, IEC 60559 binary floating point: types, operators, conversions, translation-time and execution-time evaluati... | `AN-F-iec60559-binary-fp` |
| `AN-G` | — | Annex G, complex arithmetic. Claimed when `TY-8`, `LIB-5` and `TY-9`'s decision allow it. | `AN-G-complex-annex-g` |
| `AN-H` | — | Annex H, interchange and extended types (`TY-10`), their constants and conversions. | `AN-H-interchange-annex-h` |
| `AN-K` | — | Annex K, bounds-checking interfaces: library only. | `AN-K-bounds-checking-macro` |
| `AN-L` | — | Annex L, analyzability: bounded undefined behaviour mode behind a flag. `__STDC_ANALYZABLE__` defined only under it. | `AN-L-analyzable-mode` |
| `AN-J` | — | Annex J.3: a generated document answers every implementation-defined behaviour and J.4 every locale-specific one, per... | `AN-J-impl-defined-annex-j` |
| `AN-I` | — | Annex I common warnings, each a catalogued diagnostic. | `AN-I-common-warnings` |
| `AN-D` | — | Decimal floating point as one switch (`TY-7`, `CV-5`, `HDR-3`, `HDR-10`, `RT-2`). | `AN-D-decimal-annex-d` |
| `AN-V` | — | Atomics, threads and complex each have a tested off state that defines the matching `__STDC_NO_*__` macro. | `AN-V-conditional-feature-off`, `AN-V-reject-atomics-disabled`, `AN-V-reject-complex-disabled`, `AN-V-reject-vla-disabled` |

### §9.17 Earlier standards (14 items)

| ID | Owner | Specification Scope | `corpus/c/` Coverage |
| --- | --- | --- | --- |
| `LEG-1` | — | Trigraphs `??= ??( ??/ ??) ??' ??< ??! ??> ??-` (through C17). | `LEG-1-c89-c90-c94-dialect` |
| `LEG-2` | — | K&R function definitions with identifier lists and declaration lists (through C17). | `LEG-2-kr-function-def-c17`, `LEG-2-reject-kr-in-c23` |
| `LEG-3` | — | Function declarators without prototypes, and calls through them with default argument promotions (through C17). | `LEG-3-unprototyped-fn-c17` |
| `LEG-4` | — | Implicit `int` and implicit function declaration (C89, C90, C94). | `LEG-4-implicit-int-c90`, `LEG-4-reject-implicit-int-c99` |
| `LEG-5` | — | Mixed-prefix wide string concatenation (through C17, implementation-defined). | `LEG-5-wide-string-concat-c17` |
| `LEG-6` | — | Keywords that were macros before C23: `bool true false` from `<stdbool.h>`, `alignas alignof`, `static_assert`, `thre... | `LEG-6-c23-keywords-free-in-c17` |
| `LEG-7` | — | Before C23: `auto` as storage class only, `()` as unspecified parameters, enumerators as `int` only, no labels before... | `LEG-7-reject-constexpr-in-c17`, `LEG-7-reject-fixed-enum-in-c17` |
| `LEG-8` | — | C99 additions absent from C89: `//`, mixed declarations and code, `for` declarations, `long long`, `restrict`, `inlin... | `LEG-8-reject-designated-init-in-c90`, `LEG-8-reject-long-long-in-c90` |
| `LEG-9` | — | C11 additions absent from C99: `_Alignas _Alignof _Atomic _Generic _Noreturn _Static_assert _Thread_local`, anonymous... | `LEG-9-reject-static-assert-in-c99` |
| `LEG-10` | — | C94 digraphs and `<iso646.h>`, `__STDC_VERSION__ 199409L`. | `LEG-10-pedantic-c-modes` |
| `LEG-11` | — | Removed library names visible only in their modes: `gets` (through C99), `ATOMIC_VAR_INIT` (through C17). | `LEG-11-reject-removed-in-c23`, `LEG-11-removed-library-names` |
| `LEG-13` | — | C90 integer constant typing: an unsuffixed decimal constant that does not fit `long` is `unsigned long`, and there is... | `LEG-13-c90-int-typing` |
| `LEG-14` | — | Behaviour that changed, not features that were added: C90 `#if` arithmetic in `long` and `unsigned long`; C90 allows ... | `LEG-14-mode-behavior-differences` |
| `LEG-12` | — | Obsolescent features warned, not rejected: storage class not first, `DECIMAL_DIG`, `_Noreturn` and `<stdnoreturn.h>`,... | `LEG-12-obsolescent-warnings` |

### §9.18 Not ISO C, required by platform headers (3 items)

| ID | Owner | Specification Scope | `corpus/c/` Coverage |
| --- | --- | --- | --- |
| `EXT-1` | — | GNU family, for glibc, musl, Apple and wasi-libc headers: `__attribute__((...))`, `__extension__`, `__asm__("symbol")... | `EXT-1-gnu-headers-extensions`, `EXT-1-gnu-pp-extensions`, `EXT-1-reject-inline-asm-stmt` |
| `EXT-2` | — | Apple: nullability qualifiers, availability attributes, `__BLOCKS__` left undefined so block syntax is never reached,... | `EXT-2-apple-sdk-nullability-and-stdio`, `EXT-2-pragma-once-and-include-next` |
| `EXT-3` | — | Microsoft, for UCRT and Windows SDK headers: `__declspec`, calling convention keywords, `__int8 __int16 __int32 __int... | `EXT-3-msvc-int-keywords-and-pragma`, `EXT-3-pragma-diagnostic-and-push-macro`, `EXT-3-reject-msvc-try-seh` |

## 4. §4.6 Incremental Memoization Soundness Suite (`SND-01`–`SND-26`)

| Hazard ID | `corpus/c/` Case(s) |
| --- | --- |
| `SND-01` | `SND-01-pragma-once-two-orders` |
| `SND-02` | `SND-02-cmd-define-header-only-ident` |
| `SND-03` | `SND-03-unconditional-redef` |
| `SND-04` | `SND-04-header-ends-in-fn-macro-name` |
| `SND-05` | `SND-05-include-in-enum-and-body` |
| `SND-06` | `SND-06-pshpack-pragma-header` |
| `SND-07` | `SND-07-c90-vs-c17-line-comment` |
| `SND-08` | `SND-08-identical-trees-nested-quote-include` |
| `SND-09` | `SND-09-nested-push-pop-macro-across-include` |
| `SND-10` | `SND-10-embed-edited-resource` |
| `SND-11` | `SND-11-embed-two-byte-comma-and-array` |
| `SND-12` | `SND-12-tag-incomplete-then-complete` |
| `SND-13` | `SND-13-typedef-changes-header-parse` |
| `SND-14` | `SND-14-pshpack-struct-layout` |
| `SND-15` | `SND-15-include-in-enum-list` |
| `SND-16` | `SND-16-untagged-struct-one-vs-two` |
| `SND-17` | `SND-17-anon-types-vs-typedef` |
| `SND-18` | `SND-18-body-edit-beside-file-local-struct` |
| `SND-19` | `SND-19-static-inline-dual-unit-static-local` |
| `SND-20` | `SND-20-extern-after-inline` |
| `SND-21` | `SND-21-signature-edit-unchanged-body` |
| `SND-22` | `SND-22-body-edit-beside-file-local-struct` |
| `SND-23` | `SND-23-enum-const-inlined-callee` |
| `SND-24` | `SND-24-mutually-recursive-scc` |
| `SND-25` | `SND-25-callee-defined-after-caller` |
| `SND-26` | `SND-26-icf-address-taken-distinct-fnptrs` |

## 5. Explicit Out-of-Scope Exclusions Manifest (§9.18 & §10.3)

The following constructs, languages, and tooling features are **explicitly excluded** from
`silk cc` per §9.18 and §10.3. Non-conforming extensions that reach the C front end are
diagnosed deterministically rather than silently miscompiled, and projects requiring them
can route individual files to Clang via per-file compiler selection (M7).

| Excluded Area | Policy / Diagnostic | Rationale & Fallback |
| --- | --- | --- |
| **GNU inline assembly bodies** (`asm("mov ..." : ...)` beyond symbol labels) | Rejected with `C0194` (`InlineAsmBodyNotSupported`) | Only `__asm__("symbol")` / `__asm("symbol")` declaration symbol labels are accepted (`EXT-1`); inline asm machine templates stay out of scope (§9.18). Route affected translation units to Clang. |
| **GNU nested functions** | Rejected with `C0195` (`UnsupportedExtensionConstruct`) | Non-standard GCC trampoline extension outside ISO C23 and outside `EXT-1` platform header requirements (§9.18). |
| **GNU vector types** (`__attribute__((vector_size(...)))` / `ext_vector_type`) | Rejected with `C0195` (`UnsupportedExtensionConstruct`) | Non-standard SIMD extension outside ISO C23 and outside `EXT-1` (§9.18). |
| **Computed `goto` / labels as values** (`&&label`, `goto *ptr`) | Rejected with `C0195` (`UnsupportedExtensionConstruct`) | Non-standard GCC extension outside ISO C23 and outside `EXT-1` (§9.18). |
| **Microsoft SEH** (`__try` / `__except` / `__finally` / `__leave`) | Rejected with `C0193` (`MsvcSehNotSupported`) | Explicitly rejected under `EXT-3` (`corpus/c/EXT-3-reject-msvc-try-seh`); Windows ABI exception handling stays on Clang/MSVC. |
| **GNU & Microsoft extensions beyond `EXT-1`–`EXT-3`** | Rejected with `C0195` (`UnsupportedExtensionConstruct`) | `EXT-1`–`EXT-3` cover only extensions required to parse glibc, musl, Apple SDK, wasi-libc, and UCRT/Windows SDK headers (§9.18, §10.3). |
| **C++, Objective-C, Objective-C++** | Out of scope (§10.3) | Remain compiled via Clang; `silk cc` targets ISO C (`c89`–`c23`) and `gnu89`–`gnu23` only. |
| **Sanitizers, code coverage, and PGO for C** | Out of scope (§10.3) | AddressSanitizer, UBSan, TSan, coverage instrumentation, and profile-guided optimization for C are not implemented in `silk cc`. |
| **C Language Server (LSP)** | Out of scope (§10.3) | The incremental store supports LSP-style queries in principle, but shipping a C LSP is explicitly outside the M1–M9 plan. |
| **Authoring a full C standard library (libc)** | Out of scope (§10.3) | `silk cc` ships only compiler-owned freestanding/glue headers (`HDR-1`–`HDR-13`) and runtime support routines (`RT-1`–`RT-4`); hosted C libraries come from platform SDKs / sysroots / bundled `wasi-libc`. |
