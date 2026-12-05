# Acceptance corpus

The shared acceptance corpus is plain data, read and judged by the `corpus` tasks of the `ci`
package (`ci/src/corpus/`). `native/<name>/` holds a program that compiles and runs natively;
`invalid/<name>/` holds a program that compilation must reject. Program names use only letters,
digits and hyphens.

## Program files

| File              | Required | Contents                                                                              |
| ----------------- | -------- | ------------------------------------------------------------------------------------- |
| `main.silk`       | yes      | The program the native compiler builds, as module `memory/driver`.                    |
| `outcome.json`    | yes      | What compiling and running the program must produce (schema below).                   |
| `reference.silk`  | no       | The portable program, when native compilation runs a different `main.silk`.           |
| `imports/**.silk` | no       | Further modules of the program. `imports/errors/kinds.silk` is module `errors/kinds`. |
| `c/*.c`           | no       | C translation units compiled and linked into the program. `c/stub.c` is unit `stub`.  |
| `windows-imports/*.def` | no | Explicit system-DLL export definitions for Windows C fixtures, built with `llvm-dlltool`. A named definition replaces that library's `dynamicLibraries` entry on Windows. |
| `expected.stdout` | no       | The exact bytes the program writes to standard output. Absent means not checked.      |
| `expected.stderr` | no       | The exact bytes the program writes to standard error. Absent means not checked.       |

The Windows `foreign-libc-*`, pointer/libc, and libm-order fixtures explicitly import the Windows
system CRT for their C-library contracts. These imports belong to those fixtures; ordinary Silk
programs and the compiler keep their no-CRT link. Lifecycle-output C witnesses use direct OS
byte output from `fixtures/c-output.h` on both Windows and Unix.

A source file may splice in the current text of a repository file with a `/*@splice {...}*/`
directive instead of keeping a copy; `ci/src/corpus/Splice.silk` documents the forms.

## `outcome.json`

Write it as canonical JSON: keys sorted, two-space indentation, one trailing newline.

| Key                | Required | Value                                                                                                                                                                                          |
| ------------------ | -------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `schemaVersion`    | yes      | `1`.                                                                                                                                                                                           |
| `expected`         | yes      | `{"kind": "completes", "exitCode": N}`, `{"kind": "trap"}` with an optional `"windowsStatus": N` (the exact unsigned exception status required on Windows), or, under `invalid/` only, `{"kind": "rejected", "diagnostics": [{"code": "SEM0051", "span": "2:31-2:54"}]}`: every diagnostic in reported order, its span in `main.silk` as 1-based `line:column-line:column` counting characters. |
| `runs`             | no       | Separate runs of the one executable: `[{"arguments": ["a"], "closeStderr": true}]`. Each run must produce the expected outcome and output. One run without arguments otherwise.                |
| `profiles`         | no       | Native profiles the contract must hold under: `[{"debug": true, "name": "debug", "optimization": "none"}]`.                                                                                    |
| `dynamicLibraries` | no       | System libraries to link, such as `["m"]`.                                                                                                                                                     |
| `components`       | no       | Runtime components bound to program declarations: `[{"bindings": [{"declaration": "refuse", "module": "test/refusing_storage", "operation": "acquire"}], "capability": "execution-storage"}]`. |

## Running the corpus

From the repository root, `silk task --manifest-path ci/silk.toml --stdlib stdlib corpus --help`
lists the `run`, `build`, `judge`, `inspect-glibc` and `check-roots` tasks and their options.

## Pinned track

`track.json` names the cases that must pass. Add a case once it passes with the current compiler.
