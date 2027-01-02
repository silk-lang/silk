# Workspaces, progress and watch mode

A workspace lets you run several projects from one directory. A **member** is a
project with its own working directory, targets, tasks and local state. A **module**
is a source file reached through an import. Adding a member does not make its
modules importable or run its tasks when a package imports it.

## Cache locations

The shared root is `$SILK_HOME/cache/v1`, falling back to `$HOME/.silk/cache/v1`.
Silk uses absolute home paths. With neither available the default persistent
compiler store is disabled. Local projects and worktrees can use the same store.

| Location | Contents |
| --- | --- |
| `silk/<compiler>/` | Silk module and function records, file scans and whole-build checks |
| `silk-pp/<compiler>/` | Silk preprocessor records |
| `cc/<compiler>/` | C compiler records |
| `llvm-obj/` under each compiler store | LLVM objects keyed by target, code generation settings and fragment/debug contents |
| `steps/` | [Opt-in generator outputs](package-build-plan.md#sharing-generated-files) |
| Project `.silk-cache/` | Outputs, task executable, build requests, locks, step stamps and test results |

Compiler identity uses the executable size and timestamps. Within a compiler store,
a module key includes its canonical identity, tokens, target, compilation settings
and imported interfaces. Backend, optimization and debug settings distinguish
generated fragments. Debug and test fragments also key on source paths. An
unchanged build checks the entry, root, output path and watched file stamps.
Moving a project can therefore require a fresh scan while reusing compiled code.

Each immutable segment has a mapped lookup table. A short lock protects
publication of the segment list and compaction. Concurrent compilers can read
the previous snapshot and merge independent results. The segment store compacts
when it exceeds 64 segments, 524,288 entries or 1 GiB per compiler namespace.
These limits exclude separate LLVM objects, Git checkouts and generated files.

An explicit `--cache-dir DIR` on a project puts compiler records in `DIR/compiler`
and task compiler records in `DIR/tasks-cache`. A target's explicit
`TargetSpec.cacheDir` takes precedence for that target. The workspace runner
rejects a project directory override spanning several members because their
mutable outputs and locks would collide.

## Try it in Silk

From the repository root, using a [workspace-aware compiler](../README.md#building-silk):

```sh
silk build                                  # compiler/.silk-cache/out/silk
silk build --all -j 8                       # Compiler and LSP, sharing eight slots
silk build -m lsp                           # lsp/.silk-cache/out/silk-lsp
silk test -m compiler --target lang_tests   # One named suite
silk run -m compiler -- --help              # Pass --help to the new executable
silk task --list                            # Root tasks: publish and pin
silk graph test --json                      # Inspect the five configured test jobs
silk build --all --watch                    # Rebuild affected members on changes
```

Both ordinary builds use the invoking compiler. The LSP does not need to wait
for a new compiler. The [release and bootstrap checks](../compiler/README.md)
deliberately use different compilers at successive stages and remain separate.

## Define a workspace

Create `silk.work.toml` at the root. This example assumes four existing projects,
a `generate` task in `schema/tasks.silk` and a `pack` task in `bundle/tasks.silk`.
Member paths are relative to the workspace file. Use unique directories inside
the workspace, without symlink aliases or crossing into another workspace.

```toml
version = 1

[members]
schema = "schema"
api = "services/api"
web = "web"
bundle = "bundle"

[defaults]
build = ["api:build", "web:build"]
test = ["api:test:unit", "web:test"]

[needs]
"api:build" = ["schema:task:generate"]
"web:build" = ["schema:task:generate"]
"bundle:task:pack" = ["api:build", "web:build"]
```

```sh
silk graph task -m bundle pack              # Show prerequisites; execute nothing
silk task -m bundle pack --name preview     # Only pack receives --name preview
silk task -m schema --list                  # Inspect a member's custom tasks
silk build -m api -m web --concurrency 2    # Repeat -m to select a subset
```

`pack` first runs `generate` once. The API and web builds can then overlap.
Packaging waits for both. Selecting just `api` does not start `web` or `pack`.
Declare actual prerequisites: a workspace job describes work that must finish,
not the source import graph. Keep [package dependencies](package-build-plan.md)
in `silk.toml` and target details in the member's `tasks.silk`.

### Selection and ordering

- Bare `build` and `test` use the matching `[defaults]` list at the workspace
  root. Without a default, Silk falls back to a local project. In a member, bare
  commands stay local. `-m` / `--member` and `--all` search upward for the nearest
  workspace. There is no recursive search for projects.
- `build --all` selects one default build per member. For tests, explicitly list
  the desired suites in `[defaults].test`; there is no `test --all`. Use one
  member for `--target`, `run` and `plan`. A `--cache-dir` override cannot span
  multiple members.
- `silk verify` needs a member at the workspace root: `silk verify -m api -m web`. It does not
  use `[defaults]`, and there is no `verify --all`.
- `silk task` stays local unless you name members. Use `silk task -m api -m web lint`
  if both define `lint`. Put runner options **before** the task name. Arguments
  after it belong to the selected task, never to prerequisites.
- Job IDs are `member:build[:target]`, `member:test[:target]` or `member:task:name`.
  In `[needs]` a general build rule applies to every target, and named rules add
  prerequisites. `run` and `verify` use build prerequisites. `plan`, help and listing skip
  prerequisites. The graph command reads declarations without evaluating project
  code. A target marked unverified may not exist until the member is evaluated.
- `silk plan -m api` produces a normal member build request for `silk compile`, not
  a workspace graph. Build generated inputs first. Replaying a request never
  discovers a workspace or executes tasks.

Identical invocations share a job. Cycles report the dependency chain. By default
Silk runs at most two jobs at once, sharing up to eight available CPU slots. Set
`--concurrency N` to cap active jobs and `-j N` / `--jobs N` to set the total
compiler budget. `-j 1` is serial. External tools can use their own threads.
Jobs in one member run serially; `run` and tasks without declared outputs run
exclusively within the scheduler. A failure blocks dependents but lets independent
work finish. `--fail-fast` stops launching new jobs after a failure.

## Generated files and task caching

Builds and tests reuse their existing compiler, step and test caches. To skip a
deterministic custom task, add metadata to `silk.work.toml`. Paths here are relative
to the **member**, not the workspace. An input directory includes its contents.

```toml
[jobs."schema:task:generate"]
inputs = ["schema.json", "templates/"]
outputs = ["generated/api.silk", "generated/web.silk"]
env = ["SCHEMA_MODE"]
cache = true
watch = true
```

Declare every input, environment key and output file. Give shared outputs one
producer and connect consumers directly to it with `[needs]`. Silk checks declared
paths for conflicts; it cannot predict arbitrary writes inside callbacks.

`cache = true` permits a skip, not a guarantee. A hit requires matching arguments,
compiler and task code, observed imports, declared inputs, environment, upstream
outputs and existing output contents. Missing or changed outputs require a rerun;
the cache does not restore files. A task that submits a target, leaves observation
incomplete or performs undeclared observed writes is not eligible. Don't opt in
tasks with side effects or untracked external state. `publish` and `pin` are
never eligible for task caching or automatic repetition.

## Progress and watch

Progress goes to stderr. `--progress=auto` shows active jobs, queued work and
elapsed time on supported terminals. Each progress bar measures modules processed
for that job, not total build time. Linking can still take time after 100%.
Reused modules came from the incremental cache; a fully cached build reports how
many modules Silk verified without compiling. Artifact paths under the current
directory are relative in the terminal and absolute in plain logs.

Use `--progress=plain` to avoid redraws (automatic when redirecting stderr),
`--progress=off` to suppress progress but keep diagnostics, or `--trace` for
compiler details. Program and task stdout remain on stdout. JSON or TAP test
output requires a single job.

`silk build --watch` and `silk test --watch` run immediately, then wait for edits.
Only one watcher can own a project directory at a time. A workspace watch locks
each selected member and its prerequisites before starting any jobs. Separate
members can be watched in parallel if their plans don't overlap. One-off builds
and tests still work. If Silk reports an existing watcher, stop it with Ctrl-C
in its terminal or run the displayed `kill -INT <PID>` command. The lock
releases automatically on exit; don't delete
`.silk-cache/watch.lock` to stop a watcher.

The supervisor keeps paths, file metadata and job ownership, not a resident
compiler, source buffers or compiler IR. Workers exit between builds. Directory
notifications on macOS and Linux wake the watcher; periodic checks of the recorded
paths catch missed events. The watcher doesn't crawl the repository.

Watch covers active imports, reached package manifests, task helpers, observed
configuration and step inputs, and observed native dependencies. The default test
runner reports observed file and directory reads, including cached tests. File
reads inside arbitrary subprocesses, custom runners or foreign code are not
automatically visible. Declare extra inputs under `[jobs."member:build"]` or
`[jobs."member:test"]` for the exact selected job. Restart to pick up environment
changes. A custom task in the prerequisite chain requires `watch = true` and
declared inputs; there is no standalone `task --watch` or `run --watch`.

Edits are grouped into a rebuild. A shared input wakes its owners and affected
consumers. Creating a missing import or a competing `foo.silk` / `foo/mod.silk`
also counts. After an error, fix the file without restarting the watcher. Edits
to `silk.work.toml` replan the workspace. Press Ctrl-C to stop.
