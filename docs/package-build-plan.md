# Packages and task-owned builds

**The manifest says where code lives. A task says what to build. Imports decide what is reached.**

This document covers local and commit-pinned dependencies, `std.build` targets and replayable build requests.
For scheduling jobs across projects without changing package resolution, see [Workspaces](workspaces.md).
See [package tools](package-tools.md) for Git version ranges, review and isolation. Registry packages are unsupported.
For a runnable project, see [the package example](../examples/packages/app/tasks.silk) and
[its commands](../README.md#local-packages).

## One project, two builds

`silk.toml` registers one source root and the packages this package may use:

```toml
[package]
name = "viewer"
source = "src"

[dependencies]
json = { path = "../silk-json" }
fixtures = { path = "../fixtures" }
```

The `[package]` table requires `name`. `source` defaults to `src`. Paths are relative to the declaring
manifest. A dependency path names a directory containing another `silk.toml`, not a directory to
search for imports. Package names and dependency aliases must be ASCII identifiers; `std` and `c`
are reserved aliases. Here `silk-json` is a directory name, not a package name. Its package might
be named `silk_json` even though the application imports it as `json`.

Unknown keys are errors. Keep the entry point, artifact kind, compiler options, generated files
and native inputs in `tasks.silk`. There is no separate test dependency table or exports list.

Select dependencies on each `build.TargetSpec` in `tasks.silk`:

```silk
import std.build

fn configure(project: &mut build.Build) -> i32 {
  var runtime: [1]str = { "json" }
  var testing: [2]str = { "json", "fixtures" }
  _ = project.addExe({
    .name = "viewer", .entry = "src/main.silk", .dependencies = build.only(runtime),
  })
  _ = project.addTest({
    .name = "integration", .entry = "src/integration.silk", .dependencies = build.only(testing),
  })
  return 0
}

fn main(argc: i32, argv: **u8) -> i32 {
  return unsafe { build.runMain(argc, argv, configure) }
}
```

Resolve relative entries from the project directory, not from `source`. Both relative and absolute
entries must name a `.silk` file under the declared source root. Below that root, each directory
name and the filename stem must be an identifier: use `src/tools/viewer.silk`, not
`src/tools.viewer.silk`. Omit `.root`; a conflicting root is an error.

`silk build --target viewer` cannot import `fixtures`; `silk test --target integration` can.
Neither opens `../fixtures` unless an import actually reaches it.

- **No task file:** the built-in task uses `<source>/main.silk` and names the target after the
  package. With neither file, the default is `src/main.silk`. Direct-file compilation and `--root`
  do not opt into manifest resolution. `silk test FILE` and `silk verify FILE` without `--root` do: they
  read the nearest `silk.toml` whose source directory holds the file.
- **Libraries:** in a package with `<source>/lib.silk` and no `main.silk`, `silk build` checks all that
  `lib.silk` leads to and writes no artifact, and `silk test` runs the tests in it. A module that only a
  `pub import` names is part of both, though a program that depends on the package can leave it out.
- **Target policy:** omitting `.dependencies` makes every declared alias available on demand.
  `build.only(names)` narrows that set. To permit none, declare `none: [0]str = {};` and pass
  `build.only(none)`. An unknown alias in the selection fails at the target; a disabled alias
  fails at its import.
- **Named tasks:** a callback can return `ctx.submit(spec)` to queue one `build.TargetSpec` for
  compilation after the task succeeds. For example, `silk task release` in the sample reuses the
  default target with `.opt = .O2`. An ordinary task that returns an exit code without submitting
  does not trigger a build, even if a previous invocation submitted one.

### Git dependencies

A dependency with `git` requires either a SemVer requirement in `version` or the full 40- or 64-digit hexadecimal commit ID in `rev`. The optional relative
`path` selects a package directory within the checkout and defaults to its root.

```toml
[dependencies]
greeting = { git = "https://github.com/silk-lang/silk.git", rev = "4a646dd22cc3e1726de098bf821794565ae077ad", path = "examples/packages/salutations" }
```

HTTPS dependencies and versioned Git sources use verified snapshots under
`$SILK_HOME/sources/v1`. Local full-commit pins retain the existing
`$SILK_HOME/git/<rev>` checkout store. Both can be reused offline. The server
must allow fetching an exact commit. A local project can also use an absolute
repository path or `file:///` URL. Within a Git checkout, source directories
and local path dependencies must remain in that checkout. Further Git dependencies
must use HTTPS or the GitHub shorthand. A frozen request records absolute source
directories, so replay requires those checkouts to remain available.

### Generated files in named tasks

`b.step(spec, generate)` checks the step cache and runs the generator on a miss during `silk build`,
`silk run` and `silk test`. During `silk task release` it only records the step. **Submitting a target
does not run its generators.** If the target needs generated files, build them first or explicitly
call `b.runStep(spec, generate)` on the `build.Build` before submitting.

`runStep` uses the same cache but can also run during unrelated tasks, listing and help. To limit
it to `release`, use the selected branch of `b.beginTask("release", ...)`, run the step there,
then get `b.taskContext()` to submit the target and pass the result to `b.finishTask(...)`.
Neither `step` nor `runStep` runs the generator during `silk plan`.

### Sharing generated files

Steps normally use local stamps. Such a step runs again after an edit of `tasks.silk` or of a
module it imports, when an input or an output has other contents, when the build has other `--cfg` names, and with
`--no-cache`. A folder among the inputs or outputs stands for all files in it. A name in `.deps` has to be that
of an earlier step. For a deterministic step whose only effects
are writing regular, non-executable files, set `.shared = true` and give it a
nonempty versioned `.salt`. See [the greeting generator](../examples/tasks_app/tasks.silk).
Include every input in the file list and encode any other influences, such as
tool versions and configuration, in the salt. Keep steps that observe the
clock, absolute checkout location or undeclared state local.

After a local miss, Silk looks in `$SILK_HOME/cache/v1/steps` using the step name,
salt, `--cfg` names, dependency output hashes, declared paths, input contents and `tasks.silk`.
Project-relative paths allow reuse across checkouts. A shared hit restores the
declared outputs (files only, no folders), updates the local stamp and reports `hit (shared)` with
`--trace`. An explicit project `--cache-dir` disables shared step storage.

## Package boundaries

Resolve the first import segment in the **importing package's** scope. `std` remains reserved;
`import c` is unchanged. A declared alias stays reserved even when disabled. Other names resolve
locally under the existing `a/b.silk` or `a/b/mod.silk` rule. Never search a list of roots.
Each dependency uses its own manifest. Enabling `json` does not let the application import
`json`'s dependencies directly.

**One public facade per package.** A dependency alias resolves only to the package's
`<source>/lib.silk`. Its `pub` declarations and `pub import` re-exports define the entire external
API. There is no manifest `exports` list. Inside `silk-json`, for example:

```silk
pub import decoder { Decoder, decode }
pub import encoder { encode }
```

Consumers write `import json { decode }` or `import json as Json` and call `Json.decode(...)`.
Reject `import json.decoder` and `import json.lib` at the import without probing the dependency's
filesystem for submodules. Even a re-exported namespace is a member of the facade, not a new import
path. Inside `silk-json`, `import decoder` still resolves normally.

Executable-only packages need no `lib.silk`. If a consumer imports a package without a facade,
report the alias and expected `lib.silk` location. Never fall back to `main.silk` or `mod.silk`.

The compiler identifies a module by **(package name, canonical local module path)**. Within one
target, reaching the same package by two aliases shares one definition. Reaching two different
source roots with the same package name is an error. Both the module graph and the graph of
reached packages must be acyclic. See [the module invariants](invariants.md) (`M1`–`M6`).

### Optional imports

A file can select imports before dependency resolution. In the import header, wrap
one or more imports in a guard using a literal flag name or the target OS.

```silk
import std.io
static if (!Build.cfg("withoutDatabase")) {
  import database { Connection }
}
static if (Build.cfg("embedded")) {
  pub import assets { manifest }
}
static if (Target.os == TargetOs.Windows) {
  import filesystem.windows as fs
} else {
  import filesystem.posix as fs
}
```

Use the same guard at declaration or statement sites that refer to these names.
Pass flags with `--cfg` or the target's `cfgs` list. A disabled block contributes no
import edges, exported names or package dependencies to a plan. The manifest
alias remains reserved. The scan cache includes the selected flags and target OS.

The header scanner recognizes `Build.cfg("name")`, `!Build.cfg("name")` and
`Target.os` compared with a literal `TargetOs` variant using `==` or `!=`.
For a cross-build the comparison uses the requested target. Use a braced
`else` to select a fallback import. Both arms can bind the same alias. Each group
contains only newline-separated imports, including public, test and C imports.
Nested guards and general expressions belong in declarations after the import header.

In a project configuration callback, `project.hasCfg("name")` queries the
command-line flags. Use it to choose matching host libraries. Flags supplied
by an individual target apply only when compiling that target.

## From task to compiler

1. **Bootstrap.** Compile only the root `tasks.silk` for the host, with its local helpers and `std`.
   Never run dependency tasks. Keep host bootstrap independent of the target it will describe.
2. **Select.** The task returns target intent: entry, allowed aliases, artifact, settings and step
   outputs. Keep this internal to the runner. Select the requested target before resolving imports.
3. **Resolve.** Reuse the import-header scanner. Follow allowed edges lazily, opening dependency
   manifests only on first use. Materialize required generated files before scanning their imports.
   Record a versioned `BuildRequest` with the root package ID, entry, normalized settings and a
   table of reached packages, each with its source root and its own alias-to-ID edges. Keep that
   table target-local. Do not serialize tasks or a flattened global import map.
4. **Compile.** `silk compile request.json` validates and consumes that table without opening a
   manifest, running tasks or fetching anything. Replay requires the referenced sources and generated
   files. A new import missing from the recorded graph requires a fresh plan, not ambient discovery.

## Planning, replay and editor analysis

`silk plan --target viewer > request.json` runs project configuration, but not build steps. If a
generated input is missing, build first to materialize it, then plan again. A successful build also
writes the resolved request to `.silk-cache/requests/request.json` by default.

With a manifest, the version 2 request contains only the selected target. Its `rootPackage` names
the starting package. Each entry in `packages` records a `name`, an absolute `source` directory,
`dependencies` mapping reached aliases to package names, and `reserved` names for disabled or
unreached aliases. Those names prevent a new import from silently resolving to a local module.
Manifest-free projects retain version 1 requests without a package table.

`silk compile request.json` reads current source contents, not a snapshot. It uses the recorded
paths and bindings even if a manifest changes. Re-plan after moving packages, changing a binding
or adding an import that needs a new package edge. Rebuild if a generated file needs refreshing.

Editor analysis needs neither a plan nor a build. It reads the nearest `silk.toml` whose source
directory holds the open file and follows its dependencies, all of them enabled. It never runs
project tasks or fetches a Git dependency. Build once to fetch those and to create generated inputs.
