# Acceptance corpus

The shared acceptance corpus is plain data: one directory per program, read and judged by the
`corpus` tasks of the `ci` package (`ci/src/corpus/`). `corpus.mjs` reads the same data for the
Node developer tools `compiler/scripts/WasmCorpus.ts` and `compiler/scripts/RepositoryCoverage.ts`.

- `native/<name>/` holds a program that compiles and runs natively.
- `invalid/<name>/` holds a program that compilation must reject.

A program's name is its directory name. Programs are ordered by name. Running one program reads
only its own directory and the files it splices.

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

An empty `expected.stdout` asserts empty output; a missing one asserts nothing.
For a Windows-specific trap contract, `expected.windowsStatus` names the exact unsigned
exception status. For example, SEH foreign-unwind guards require `3221226505` (`0xC0000409`,
fast fail), distinguishing Silk's guard from the original exception escaping unhandled.
Other targets retain their trap contract.
The Windows `foreign-libc-*`, pointer/libc, and libm-order fixtures explicitly import the Windows
system CRT for their C-library contracts. These imports belong to those fixtures; ordinary Silk
programs and the compiler retain their no-CRT link. Lifecycle-output C witnesses use direct OS
byte output from `fixtures/c-output.h` on both Windows and Unix.

## `outcome.json`

The file is canonical JSON: keys sorted, two-space indentation, one trailing newline, as
`formatOutcome` in `corpus.mjs` writes it. Write it with `formatOutcome` or by hand in that form.

| Key                | Required | Value                                                                                                                                                                                          |
| ------------------ | -------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `schemaVersion`    | yes      | `1`.                                                                                                                                                                                           |
| `expected`         | yes      | `{"kind": "completes", "exitCode": N}`, `{"kind": "trap"}`, or, under `invalid/` only, `{"kind": "rejected", "diagnostics": [{"code": "SEM0051", "span": "2:31-2:54"}]}` (see below).          |
| `runs`             | no       | Separate runs of the one executable: `[{"arguments": ["a"], "closeStderr": true}]`. Each run must produce the expected outcome and output. One run without arguments otherwise.                |
| `profiles`         | no       | Native profiles the contract must hold under: `[{"debug": true, "name": "debug", "optimization": "none"}]`.                                                                                    |
| `dynamicLibraries` | no       | System libraries to link, such as `["m"]`.                                                                                                                                                     |
| `components`       | no       | Runtime components bound to program declarations: `[{"bindings": [{"declaration": "refuse", "module": "test/refusing_storage", "operation": "acquire"}], "capability": "execution-storage"}]`. |

## Rejected programs

A program under `invalid/` lists every diagnostic compilation must report, in the order the
compiler reports them: its code and its span in `main.silk` as `line:column-line:column`, both
1-based and counting characters. Messages are never compared. The corpus run checks the exact
list: a program still rejected with a different list is reported as a `DIAGNOSTIC_PARITY` gap,
and an accepted program fails.

## Splices

A source file may contain `/*@splice {...}*/` directives. The reader replaces each one with text
from a repository file, so a program can test the current text of a file it shares, such as a
standard-library module or an example, without keeping a copy:

- `{"file": "examples/algorithms/sieve/main.silk"}` splices the whole file.
- `{"file": "...", "from": "fn lengthsAdmitted(", "to": "fn validate("}` splices the section from
  the first `from` up to the next `to`.
- `{"file": "...", "declaration": "struct Length64Transition {"}` splices one top-level
  declaration, from its header through its closing brace line.

Paths are relative to the repository root. Source positions in diagnostics and reports are those
of the expanded text.

## Adding a program

Create `native/<name>/` or `invalid/<name>/` with `main.silk` and `outcome.json`, plus any
optional files. Names use letters, digits and hyphens. No index needs updating.

## Running the corpus

The `ci` package's tasks run the corpus with the compiler under test named by `--compiler`, and
are built by the pinned seed. `SILK_COMPILER` cannot name it: `silk task` sets it to the compiler
that built the tasks. From the repository root:

```sh
silk task --manifest-path ci/silk.toml --stdlib stdlib corpus run --compiler <silkc> [--cases a,b|@file] [--kind native|invalid] [--select target] [--keep <dir>]
silk task --manifest-path ci/silk.toml --stdlib stdlib corpus build --compiler <silkc> --target <triple> --out <dir> [--select target] [--platform <toml>]
silk task --manifest-path ci/silk.toml --stdlib stdlib corpus judge <dir> [--launcher "<program> <arguments>"]
silk task --manifest-path ci/silk.toml --stdlib stdlib corpus inspect-glibc <dir> <interpreter>
silk task --manifest-path ci/silk.toml --stdlib stdlib corpus check-roots --compiler <silkc> [--cases a,b]
```

`SILK_CLANG` names the C driver the compiler links with, as it does for the compiler.

`corpus run` builds every selected program under each of its profiles, runs it, and judges it
against its outcome, up to one case per processor. It fails when a case fails, when a case on the
pinned track does not pass, when an invalid program is accepted only because its errors sit in a
body the build did not borrow-check, and when a build leaves any body without borrow checking.
Other structured gaps are reported and allowed. It also fails when the selection is empty, and
`--select target`, the subset whose result can depend on the target, fails below the floor
`TARGET_FLOOR` in `ci/src/corpus/Selection.silk`.

Each case is a cached build step under `build/ci/corpus`. Its key names the case's directory, every
file it splices, the compiler under test, the C driver, the standard library, the C fixture
headers and the harness's own source, so a rerun with nothing changed builds and runs nothing. A
case that did not pass is never reused.

`corpus build` builds the selected programs for another target into a bundle: one directory per
case with `contract.json` and one directory per profile holding the program, and `cases.txt`
listing the cases it holds. `corpus judge` runs a bundle on the machine of its target, and
`corpus run --keep <dir>` keeps the self-contained programs of a host run in the same layout.
`corpus judge` and `corpus inspect-glibc` fail unless the bundle holds exactly the cases its
`cases.txt` lists, and at least one. `--out` and `--keep` replace only an empty directory or an
earlier bundle; they refuse any other path. A bundle's `native-only.txt` names the selected cases
that need target headers or libraries; run them on the target with
`corpus run --cases @<bundle>/native-only.txt`.

## Pinned track

`track.json` names the cases that must pass. Add a case once it passes with the current compiler.
The run fails when the track names a case twice or a case the corpus does not have.
