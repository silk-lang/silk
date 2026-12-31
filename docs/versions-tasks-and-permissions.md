# Versioned packages, remote tasks and permissions

**Design proposal · Based on [main at 8c1853876](https://github.com/silk-lang/silk/commit/8c185387645f959734e4ef1266da771917b769d3).**
This document records design goals and release gates. See the [package tools guide](package-tools.md) for the implemented interface and remaining limitations.

A developer should be able to try a tool from GitHub, see which files it wants and
run it again offline. A library consumer should be able to import a decoder without
accepting the file access of a sibling export. Both need the same answers.

1. **Which code?** Resolve a version once and pin the exact source.
2. **What could run?** Explain the operations reachable from the selected task or import.
3. **What can it actually access?** Have the caller grant specific resources and enforce
   those limits outside untrusted code.

Ship the first remote command for **existing named tasks at a full GitHub commit**.
It can be useful before a registry, a range solver or a new language feature exists.
Make enforced isolation a release condition. Add import assertions once people can
see and evaluate the compiler's reports.

## What the experience should look like

A maintainer publishes a formatter with a named `format` task in `tasks.silk`.
A user tries it without installing it or changing their project's dependencies.

```sh
silk x --inspect github:acme/tools@1.4.2 format
silk x github:acme/tools@1.4.2 format -- --check
silk x --offline github:acme/tools@1.4.2 format -- --check
```

Example first run, after resolution and isolated compilation, before starting the task host.
The hashes are abbreviated for display.

```text
github.com/acme/tools  1.4.2  91ab72…  task format
Linux sandbox · all code in this task shares these grants

Read     ./src/         → /work/src/   including files below it
Create   ./formatted/   ← /out/        new files only, review before copying
Env      NO_COLOR                       value hidden
Denied   other caller files, other host variables, network, child processes

Reason   format → render → palette → std.env.get("NO_COLOR")
Review   [d]eny  [e]dit grants  [o]nce  [r]emember for this project and revision
```

The user can decline any requested resource. Keep the task inside the smaller grant
and explain a resulting denial where the host can observe one. Reuse a remembered
decision for an identical invocation. Print the pinned revision on every run.
A changed revision shows both the code change and the permission delta, even if the
delta is empty. Never prompt inside the guest. In CI, require an immutable resolution
and an externally supplied policy, including an explicit empty policy for a zero-access
task. Missing approval fails with a machine-readable explanation.

## Prior art and decisions

| Evidence | Decision for Silk |
| --- | --- |
| [SemVer 2.0](https://semver.org/) defines precedence and ignores build metadata. [Cargo](https://doc.rust-lang.org/cargo/reference/specifying-dependencies.html) defines its own range grammar and [locks resolutions](https://doc.rust-lang.org/cargo/guide/cargo-toml-vs-cargo-lock.html). | Keep compatibility, build identity and source integrity separate. Use one range dialect everywhere. |
| [npm exec](https://docs.npmjs.com/cli/v11/commands/npm-exec/) separates arguments with `--` and can assume yes in CI. [uvx](https://docs.astral.sh/uv/guides/tools/) keeps a tool's dependencies separate from the current project. | Reuse the invocation conventions and a private tool graph. Require explicit CI authority. Dependency isolation alone gives no filesystem protection. |
| [Deno](https://docs.deno.com/runtime/fundamentals/security/) scopes file and environment grants and documents the shared authority of code in one runtime, including the danger of FFI and subprocesses. | Show the exact scope and who shares it. Enforce native limits at the process boundary. |
| [LavaMoat](https://lavamoat.github.io/guides/policy/) separates generated policy from reviewed overrides. [Cargo Vet](https://mozilla.github.io/cargo-vet/) supports reviewing changes between versions. | Keep compiler evidence separate from user approval. Review upgrades as diffs and retain the reasons behind each permission. |
| [Koka, §3.2.3](https://koka-lang.github.io/koka/doc/book.html) propagates the effect of a callback through higher-order functions. [JavaScript import attributes](https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Statements/import/with) let a consumer require a property of the imported resource. | Specialize summaries using the actual callback. Let consumers assert limits at an import without granting authority there. |
| [Flatpak](https://docs.flatpak.org/en/latest/sandbox-permissions.html) starts with limited host visibility. [Bubblewrap](https://github.com/containers/bubblewrap#sandbox-security) leaves policy to the caller. [Bazel](https://bazel.build/docs/sandboxing) documents undeclared reads and sandbox fallback. | Start from an empty filesystem view, isolate compilation too and refuse unsupported enforcement. |
| [Wasmtime](https://docs.wasmtime.dev/security.html) isolates guest memory and exposes host functions explicitly. Its [host context](https://docs.wasmtime.dev/api/wasmtime_wasi/struct.WasiCtxBuilder.html) controls preopened directories and environment. | For stronger isolation inside one app, put a dependency behind a narrow Wasm interface. Avoid granting a whole directory for a single file. |

## 1. Compiler and package versions

Use [`std.semver`](../stdlib/semver/README.md) directly. Use `Version.parse` for
identities and `VersionRange.parseNpm` with `matches` for requirements. A full bare
version is exact in this dialect. Reject empty requirements. Explain errors at the
manifest field using the parser's offset. Use `comparePrecedence` for ordering.
Build identifiers distinguish artifacts but cannot silently break a tie between
different releases. Require an exact build ID or commit for ambiguous matches.

### Compiler releases

Today [the publisher](../tasks.silk) uses `COUNT-SHORTSHA`, with independent
`latest` and `pinned` pointers. [The installer](../install.sh) selects an ID and
verifies a target archive. Preserve these identities and the ability to roll back.

- Choose the next release line once in a tracked version file. For example, a main
  build could report `0.4.0-dev.11660+g211641b2ebcd`. A release cut reports
  `0.4.0` only for an explicitly authorized stable release. Never overwrite a
  published stable version. Keep historical builds identifiable by ID.
- Compute metadata once before the [release matrix](../.github/workflows/release.yml)
  builds either target. Today's full history is fetched in the publish job. Move
  that calculation earlier and pass identical data to both builds and publication.
  Embed it in the compiler, independent of the user's checkout. Label unstamped
  local builds explicitly and keep bootstrap inputs reproducible.
- Add `silk --version` and `silk --version --json` in [main](../compiler/src/main.silk).
  Report SemVer, release ID, full commit and host target. Extend `releases.json`
  with a version index and per-target checksums. Validate both archives' reported
  identities before advancing the index. Keep `--release ID`, add `--version VERSION`
  to the installer and test both against the same manifest. Sign the index with a
  separately trusted key before allowing automated toolchain acquisition.
- Define the public contract in the release guide. After 1.0, incompatible changes
  to supported source, CLI, manifest or stdlib APIs require a major, additions a
  minor and fixes a patch. Before 1.0, put breaking changes in a new minor. Apply
  the same policy to package facades and documented task arguments. Flag wider
  access as a security-relevant change at **every** version. Never infer consent
  from a compatible version.

### Project manifests

```toml
[package]
name = "viewer"
version = "1.3.0"
silk = "^0.4.0"

[dependencies]
codec = { git = "https://github.com/acme/codec.git", version = "^1.2.0" }
theme = { path = "../theme", version = "1.0.0" }
```

`package.version` names this package. `package.silk` constrains the invoking
compiler. A dependency's `version` constrains that dependency. Keep unversioned
local and commit-pinned projects usable. Require a declared version for tag
selection. A path constraint checks the manifest at that path. For Git, require
one selector, either `rev` or `version`. Preserve the optional repository subdirectory.

Check the root's compiler constraint before compiling `tasks.silk` and each reached
package's constraint before using its sources. Report the dependency chain,
required range and running version. No project may download, downgrade or replace
the caller's compiler. A developer can pin the exact release ID in CI independently.
`^0.4.0` admits stable 0.4 patches, `^0.0.3` stops before 0.0.4, and a dev build
needs an explicit prerelease comparator on that same core, e.g. `^0.4.0-dev.0`.
Document this prominently while Silk primarily ships dev builds.

## 2. One source resolver

Factor source handling out of [packages.silk](../compiler/src/lang/packages.silk)
and [git_checkout.silk](../compiler/src/lang/git_checkout.silk). Packages and
`silk x` share the same operations.

```text
source + selector + subdirectory
  → list candidates when needed
  → resolve to canonical origin + immutable revision + subdirectory
  → fetch, verify and publish a read-only snapshot
  → read package or task metadata as data
```

- Keep local paths and pinned Git. Expand `github:owner/repo` into canonical HTTPS
  Git. Start remote tasks with public GitHub only. Later enable other approved
  HTTPS hosts and registry archives with the same identity and integrity checks.
  Providers are trusted tool code. A dependency cannot install a resolver, change
  mirrors or redirect to a different source when resolution fails.
- For a full commit reuse the existing commit check and per-commit publication
  lock. Harden the transport for untrusted requests. Disable inherited Git config,
  helpers, hooks, filters, prompts and arbitrary redirects. Restrict egress for
  nested sources too. Reject traversal, ambiguous filesystem aliases, special
  files and submodules for remote tasks. Verify a reused checkout against its
  original trusted digest or reconstruct it from verified objects before first use.
  Bound fetch sizes and time. Keep fetch credentials out of every later phase.
- Use [`std.git` reference discovery](../stdlib/git/README.md#list-remote-references)
  for tags. Accept `v1.2.3` at the root and `tools/fmt/v1.2.3` for that subdirectory.
  Peel annotated tags to commits and verify the selected manifest version. A tag
  mismatch is an error. A hash pins bytes, but first use still trusts the selected
  repository. Display the canonical origin and any verified signer separately.
- Keep [M1–M6](invariants.md) and [task selection](package-build-plan.md).
  Resolve only enabled aliases reached by active imports. Preserve one source
  root per package name per target. For ranges, prefer valid locks, then try
  highest compatible versions in deterministic order. If a later import excludes
  a choice, backtrack and rediscover the changed candidate's active edges.
  Bound the search and show both constraint paths on conflict. Never execute
  dependency tasks while solving.
- Write a project-local, versioned `silk.lock` atomically after successful
  resolution. Record target/configuration, owner-to-alias edges, declared names,
  versions, canonical origins, subdirectories, commits and SHA-256 snapshot digests.
  Keep local paths relative and mutable. Merge independent target entries under
  a lock. Never key the entire build on unrelated lock entries.
- `silk update codec` deliberately re-resolves a selection and shows the diff.
  A moved tag for a locked version requires explicit replacement review.
  `--locked` forbids edits or new resolutions, `--offline` forbids network access.
  A warm build skips network lookup and tag refresh. Reuse the
  same semantics for a private task lock under `$SILK_HOME`. Allow exporting that
  lock for CI. A remote repository's lock can constrain its own graph, never
  approve code or dictate host paths. Offer `silk x --update` for the selected
  tool. Fetch and review a candidate before switching the remembered resolution.
- Keep [request replay](package-build-plan.md#planning-replay-and-editor-analysis)
  separate. A lock selects sources. A build request binds the chosen target to
  current files. Preserve offline, manifest-free `silk compile`. Bind any safety
  report to the actual replay inputs and recompute on changes. The LSP stays
  offline and never runs tasks. Report unavailable evidence explicitly.

## 3. Run an existing project's task

Add `x` as a separate verb in [main](../compiler/src/main.silk), before local
workspace discovery. Reuse the named task protocol from [`std.build`](../stdlib/build/mod.silk).
Keep the remote project, the caller's directory and the writable task scratch space distinct.

```sh
silk x github:silk-lang/silk@8c185387645f959734e4ef1266da771917b769d3 --path examples/tasks_app greet -- --name Ada
silk x github:acme/tools@1.4.2 --member docs render -- guide.md
silk x 'github:acme/tools@^1.4.0' format -- --check
```

The first line targets [a real project](../examples/tasks_app/tasks.silk). Support
full revisions first, then tags, ranges and workspace members. Require a selector
initially. Parse runner options before the task name. Forward the remaining arguments
as an argv array, stripping one optional separator. Preserve exit status. Never
interpret a shell string or search the local PATH for a task of the same name.

**Inspection must not invoke the current task runner.** Today
[`runTasks`](../compiler/src/lang/build_request.silk) compiles a native host, runs
configuration even for listing, then may consume a build request. [`runStep`](package-build-plan.md#generated-files-in-named-tasks)
can run during help. Add optional, data-only metadata to `silk.toml` for discovery
and resource requests. This also lets package authors publish a clear contract.

```toml
[package]
name = "tools"
version = "1.4.2"

[tasks.format]
about = "Format source files"
read = ["src/"]
create = ["formatted/"]
env = ["NO_COLOR"]
```

`--inspect` reads metadata only and labels it **author-declared**. With no metadata,
say discovery is unavailable and allow an explicitly named task with zero caller
resources. An optional isolated listing can come later. For a workspace, resolve
only the named member. Refuse jobs that require unsupported prerequisites until
each job has its own review and sandbox. Never inherit the caller's workspace jobs.

### Execution boundary

Assume hostile manifests, sources, build instructions, cached project files and
native binaries. Trust the installed supervisor, approved toolchain and isolation
backend. A compromised host or kernel, side channels and malicious use of data
the caller deliberately shares remain outside the guarantee.

| Phase | Enforced access |
| --- | --- |
| Resolve | A dedicated fetcher can reach approved origins and publish verified snapshots. It never runs project code. |
| Compile and analyze | An isolated worker sees only the snapshot, pinned compiler, stdlib, necessary headers and runtime files, plus private scratch. No caller data, host environment, network or writable shared cache. Include header processing, linker inputs and generated code here. |
| Configure and run | Launch the compiled task host inside a fresh sandbox **before its first instruction**, including native initializers. Map only authorized inputs, a private project copy, scratch and explicitly named variables. |
| Return results | Pass bounded, terminal-safe output and exit status. Validate staged regular files and publish only approved destinations after success. Discard scratch and all descendants on exit or timeout. |

Start on Linux with a reviewed namespace setup such as Bubblewrap, a minimal
read-only filesystem, private PID, IPC and network namespaces, dropped privileges,
a syscall allowlist, closed inherited descriptors and CPU, memory, disk, output and
time limits. Disable host sockets, arbitrary child processes and ambient stdin.
Use separate compile and execution profiles. Verify the policy actually took
effect. On macOS evaluate a disposable VM with the same contract. Identify the
guest OS and target clearly. Until a host passes the isolation checks, support
inspection there and refuse execution. Never silently run a remote task locally.

Keep the initial execution profile small.

- Use a sanitized environment with only synthetic task protocol variables and
  approved names. Reject loader and toolchain control variables. An environment
  grant exposes that value to **all** code in the process. Do not persist its
  value in reports, approvals or logs. A guest can print what it sees. Warn before
  handing over secrets and keep task output separate from trusted prompts.
- Interpret requests relative to the caller's selected project. For a single file
  expose only that file. Use a private copy for writable content. Resolve paths
  relative to held directory handles, reject symlinks and special files, and
  prevent traversal and replacement races during input and output handling.
  Never mount a writable caller tree. Distinguish creation, overwrite and deletion.
  Reject hard-linked inputs and outputs across trust boundaries. Show a diff
  before applying edits and reject changes if the originals have since changed.
  Exclude credentials, VCS metadata, policy and cache directories by default.
- In the first release, support callbacks returning an exit status. Reject
  `ctx.submit` requests, external programs and unsupported build steps. Never pass
  guest JSON, compiler options or cache paths to a privileged host compiler.
  Later, validate a restricted request schema and run the entire submitted build
  inside a separate worker with its own grants.

### When a local application imports a third-party library

Extend this supervisor to `silk build`, `test`, `run` and `task`. Start with
`--sandbox` and make it the default for newly fetched code once the platform
supports the complete build. Until then, require an explicit trusted-local
decision before first use of an unapproved remote dependency outside isolation,
including compilation of its C headers. The root's own `tasks.silk` may already
have executed by the time an import is discovered. Choose isolated mode before
loading an unfamiliar local project. A downloaded manifest cannot opt out.

Allow library authors to declare a per-export upper bound. Compare it with
inference and flag omissions. Give consumers an independent ceiling, for example
the following proposed rule in the consuming project's `silk.toml`.

```toml
[policy.imports.codec]
decode = []
load = ["fs.read"]
```

An empty list forbids host operations through that binding. A team can commit
this rule so a new write fails CI. Only the caller's external policy grants
access to real files. Intersect that policy with the requested resources and
explicit invocation limits, with denials taking priority. A library with no
declarations gets an inferred report and no automatic grants. Flag both a
broader inferred operation and a broader requested scope during review.

The enforced ceiling for a linked application applies to the entire process.
Show which other dependencies share each grant. An executable copied out and
launched normally has normal host authority.

## 4. Explain the code an import reaches

Expose three separate views. A package's README or manifest can understate its
needs. Execution traces miss branches. Neither can establish an upper bound.

| View | Question | Example |
| --- | --- | --- |
| Requested | What has the author asked for? | `env = ["NO_COLOR"]` |
| Inferred | What operations can this code reach? | `env.read("NO_COLOR")`, `fs.read(argument 1)`, `native.opaque` |
| Granted | What will the host permit for this execution? | Only the provided `NO_COLOR` and the file mounted at `/work/input.json` |

Add `silk permissions --target viewer --json` and a human view with `--why`.
Analyze a frozen request or explicit entry without running project configuration.
If target selection needs configuration, require an already resolved request or
isolated planning. Show coverage gaps. Give LSP hover the same cached evidence.

```silk
import codec { decode, load }
```

```text
codec@1.2.3
  decode(bytes)   no host operations found
  load(path)      may read path supplied by caller
                  load → readConfig → std.fs.readFile(path)
  save(path)      outside this import
viewer            calls decode only · no file access through codec
```

If the caller later passes `"settings.json"` to `load`, show that exact name
when proved. A value from argv stays dynamic. Require a concrete grant when
executing. Never turn an unknown path or variable into permission for everything.

### Compiler work

1. Start with a reviewed map of operations in the pinned stdlib, keyed by
   resolved declarations and implementation digests. Cover [file operations](../stdlib/fs/basic.silk),
   [environment lookup and enumeration](../stdlib/env/host.silk), directory listing,
   metadata, network, subprocesses, standard streams, time and randomness.
   Distinguish reading one variable from enumerating the entire visible environment.
   Audit low-level wrappers and implicit runtime access too. For example, the
   [allocator](../stdlib/mem/system.silk) checks environment variables on some
   Linux builds. Report runtime operations separately from a library's requests.
2. Record direct operations, symbolic resources, call edges and source spans
   while checking typed bodies. Follow aliases, `pub import`, selected static
   branches, concrete generics, providers, callbacks, implicit drops and deferred
   work. Distinguish creating a lazy effect from running it. [Effect rows](effect-rows.md)
   help explain a service requirement. A function can call `std.fs` directly or
   supply its own provider and still have no outward service requirement.
3. Compute transitive summaries to a fixed point for recursive groups. Substitute
   constants and caller arguments where justified. For unresolved dispatch, union
   the possible implementations or report unknown. Keep linked initializers,
   exports and task configuration as separate roots. Check the final link inputs
   against the report. Missing evidence must survive as a visible unknown.
4. Project the results onto **each selected binding**, then separately onto
   the target's actual calls. Namespace imports follow demanded members. Preserve
   the original import span through aliases and re-exports. Do not discover
   unused sibling modules to populate a report. Offer a separate explicit audit
   of a library's public facade. Treat the task host conservatively when dynamic
   registration prevents isolating a callback. Configuration always counts.
5. Return a witness path for every finding. On an upgrade, show the first changed
   edge, such as `decode → debugLog → std.fs.writeFile`. In strict mode reject
   violations and unbounded findings before running. Keep runtime enforcement
   active even when analysis reports no operations.

### Import-level ideas

Start with hover, `--why` and a checked-in consumer policy for CI. Then experiment
with optional assertions in the existing import header.

```text
import codec { decode } with { host: none }
import codec { load } with { host: [fs.read] }
import palette { colors } with { host: [env.read("NO_COLOR")] }
```

These examples propose syntax. An assertion sets a maximum, never an approval.
A new write behind `decode` fails at the import even if the application already
has write access elsewhere. A file-read assertion allows the operation category
during checking. Only the external grant supplies a file. A broad second import
cannot relax the first. Check assertions along each binding path before merging
module identity. Reject unknowns under a finite assertion. Keep actual host
paths and secrets out of reusable library source.

Add syntax only after measuring how often analysis yields useful answers. Update
the header scanner, parser, formatter, LSP and [import invariants](invariants.md)
together. For dynamic resources, prefer APIs like `decode(bytes)` or an explicit
reader handle. Giving a decoder bytes can eliminate its need for filesystem
authority entirely.

### Native and foreign code

An imported C type alone does not execute foreign code. Account for header reads
during compilation. Flag reached unmodeled foreign calls, assembly, unsafe memory
escape routes, dynamic loading, native objects and archives as **opaque**.
Do not classify every use of an audited stdlib wrapper as arbitrary FFI.

- **Unrestricted native process** — opaque code can do anything the process can.
  Require explicit trust in strict local policy. A symbol scan cannot prove the
  absence of I/O. Even pure-looking native Silk shares process memory.
- **Sandboxed native task** — the same code can exploit every grant of the task,
  including another dependency's data, but the outer sandbox limits host access.
  Widening a grant to help one dependency helps every dependency in that process.
- **Separate guest** — for per-package enforcement, give the package its own
  process or Wasm instance with a small request interface, validated handles and
  no shared memory. A precompiled Wasm module from any language can be checked
  against an allowlist of host imports and metered at runtime. Current
  [freestanding Wasm](../stdlib/wasm/README.md) needs a new host API and adapters.
  Ordinary native archives cannot be loaded as Wasm.

This is why the import check is valuable for review and regression prevention,
while isolation is essential when the dependency itself may be malicious.

## 5. Pay for analysis when code changes

Cache facts, compiled artifacts and approvals separately. The fast path still
enforces the grant every time. Never skip the task just because it was approved.

| Record | Reuse rule |
| --- | --- |
| Source | On acquisition verify the commit and compute a canonical SHA-256 tree digest including paths, modes and contents. Publish atomically. For an immutable verified store reuse its authenticated identity. On ordinary mutable storage verify the bytes consumed against a trusted file index and execute the same verified snapshot. |
| Function facts | Extend [body cache](../compiler/src/lang/body_cache.silk) recording and replay. Key by body, resolved references, specialization, target, cfg, compiler and stdlib identities, analysis schema and operation map. Include generated inputs, C headers and relevant native inputs. |
| Transitive report | Keep reverse call edges and a separate permission digest. Recompute affected callers until summaries stop changing. Keep permission data out of the public type interface hash. |
| Task executable | A trusted supervisor binds the artifact digest to the exact build inputs and toolchain. Verify it before use. Never load executable caches from the checkout or let a guest publish shared cache entries. |
| Approval | Store outside the project under user control. Bind to canonical origin, resolved code and dependency closure, entry/member/task, compiler, target/configuration, sandbox policy version, report, caller root and exact resource grants. Bind argument-dependent scopes after expansion. Store environment names only. |

The current [compiler store](workspaces.md#cache-locations) uses fast fingerprints
and file stamps. Use [`std.crypto.sha2`](../stdlib/crypto/sha2.silk) for security
identities. Store the trusted digest independently of the untrusted bytes.
Until immutable snapshots are available, pay the verification cost. Never accept
a timestamp or a `name@version` match alone.

For local source, inspect only reached inputs. A private helper edit must invalidate
its report even when the interface hash stays identical. Reuse unaffected importer
code under P1–P3. Changing only policy should rerun authorization without compiling.
A new upstream release does nothing until selected. A changed pin, changed executed
code, broader request or weaker isolation requires review. Allow inspection and
revocation of remembered grants. Recheck on every run, including whole-build cache
hits, request replay and watch mode. A malformed record is a miss, never permission.

Use [`std.testing.observe`](../stdlib/testing/observe.silk) and
[workspace input declarations](workspaces.md#generated-files-and-task-caching)
to suggest narrower requests. Label these as observations from one execution.
They cannot prove which operations other inputs would trigger. Never run an
untrusted task unsandboxed to learn a policy.

## Delivery order and release gates

| Milestone | Deliverable | Evidence required to ship |
| --- | --- | --- |
| 1. Release identity | Compiler metadata, installer selection, package version and compiler constraints, path and pinned-Git version checks. | Both platform artifacts and index agree. A mismatched compiler fails before task configuration. Existing ID pins work. |
| 2. Shared source handling | Canonical sources, immutable fetch, private locks and metadata-only `silk x --inspect` for full GitHub revisions. | Inspect a fixture whose configuration writes a marker. No marker, compiler launch or caller modification occurs. A tampered checkout is rejected. |
| 3. Minimum safe runner | Isolated compile and named task execution with zero caller access, then reviewed input files, staged outputs, named variables and saved approvals. | Run the existing `greet` example. A hostile fixture and a linked C fixture cannot read a sibling secret, see an ungranted variable, write through a symlink, connect out or escape via a child. Missing isolation refuses to launch. |
| 4. Version selection | Git tags, ranges, project locks, explicit updates, offline and locked modes for both consumers. | Use a local Git fixture for conflicting ranges, moved tags and prereleases. An inactive alias never triggers discovery. Replaying a frozen request performs no fetch. |
| 5. Import reports | Per-binding and per-target summaries, explanations, policy diffs, LSP hover and strict CI checks. | Adding a private write changes the report without rechecking importers. A re-export, callback, destructor and supplied provider each preserve the correct path. An unrelated export stays out. |
| 6. Stronger boundaries | Import assertions if reports are precise enough, separate guests for selected dependencies, and additional hosts and sources. | A second import cannot widen the first. Give two guests different files and prove each is denied the other's. Apply the same isolation contract on every supported host. |

Start the isolation prototype alongside milestone 1. Milestones 3 and 4 can proceed
independently after 2. Do not block safe execution on static analysis. Until
milestone 5 the prompt must say **declared only, native behavior unknown**.

Extend the existing [package and Git fixtures](../compiler/src/lang/tests/runtime.silk)
and the release smoke checks. Share setup and use Silk except where a real foreign
object or OS boundary is the behavior under test. Use local fixtures for CI.
Compare cold, warm, single-helper edit and policy-only runs via `--trace` and the
existing incremental harness. On a verified unchanged run expect zero network
requests, zero rebuilt bodies, zero recomputed summaries and zero new prompts.
Track actual verification time and bytes read separately from compilation.
Check warm reports against uncached results. Keep timing out of correctness tests.

**Recommended first demo:** run the pinned `greet` task from an empty directory,
disconnect, and repeat. Then select a new revision of a fixture that adds one
environment read and declares it. Decline the new request and show that the task
cannot obtain the value.
