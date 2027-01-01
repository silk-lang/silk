# Versioned packages and remote tasks

This is an experimental security feature. Use a disposable machine for hostile inputs.
By default `silk x` isolates compilation and execution in separate Linux sandboxes.
Native mode requires separate approval and gives the entire task your account's access.
Ordinary `build`, `test`, `run`, `task` and `compile` commands trust the local project
and its build requests. A local `tasks.silk` can run before dependency discovery.
Import checks provide review evidence. Every library in a native process can
exercise all of its grants.

## Try an existing task

The installation includes a native Silk companion, `silk-pkg`, beside the
compiler. It uses `std.cli`, `std.toml`, `std.git` and `std.http.https`.
No Python runtime, Git executable, or external sandbox program is needed.
For isolated execution, use Linux x86-64 with user namespaces, mount
namespaces and seccomp enabled. Inspection and approved native tasks do
not create a sandbox.
Unsupported hosts refuse sandboxed execution. Keep the installation, user cache and
approval files outside untrusted directories.

```sh
tool=github:silk-lang/silk@8c185387645f959734e4ef1266da771917b769d3
silk x --inspect "$tool" --path examples/tasks_app
silk x --deny-all "$tool" --path examples/tasks_app greet -- --name Ada
silk x --offline --deny-all "$tool" --path examples/tasks_app greet -- --name Ada
```

The first command reads data only. This older example has no task declarations.
The other commands print `Hello, Ada`. The task gets its own repository at
`/project`, scratch space and bounded standard output. It has no caller files,
caller environment, stdin, network or child processes. Isolated compilation
uses Direct and the installed stdlib. The runner checks the cached source and
executable on reuse. Use build mode for task build submissions and workspace
prerequisites. Put runner options before the task name. One optional `--` after
the name is removed. Remaining arguments go directly to the task.

Use a full commit, a version or a quoted range such as
`'github:owner/tools@^1.2.0'`. To select a workspace member use `--member NAME`.
For another public Git service supply `--allow-host git.example.org` and
`https://git.example.org/owner/tools.git@1.2.0`. Git credentials, hooks,
submodules, symlinks, redirects and checkout filters are unsupported.
`silk x dep:codec format` selects the caller's Git dependency and runs its
task as a separate guest. A versioned dependency must already be locked.
In isolated mode the task host must compile from the selected tree and stdlib.
The separate guest interface is argv, staged files, environment and output.
Normal library calls do not cross this boundary.

Use `--lock FILE` to create a portable task lock instead of the private default
under `$SILK_HOME/task-locks`. Use `--locked` to require it. Use `--update` to
review another release before replacing the selection. CI must use a full commit
or an explicit locked file, plus `--deny-all` or an external `--policy FILE`.

## Build or start a server

Register a named task in `tasks.silk` as usual. Choose the narrowest mode that
can run it in `silk.toml`.

```toml
[tasks.bundle]
mode = "build"
create = ["dist/"]

[tasks.serve]
mode = "native"
about = "Build the web app with Node and start a loopback HTTP server"
```

- `isolated` is the default. The task sees only the selected project, scratch
  space and approved inputs and outputs. It cannot start a process or use sockets.
- `build` runs `silk task` in a temporary writable copy of the verified repository
  inside the offline Linux sandbox. It can submit targets and start build
  subprocesses. The compiler and stdlib are available. Network access and
  external tools such as Node are unavailable. Use the usual grants for
  `/work`, `/out` and environment variables. Only files staged in `/out` can
  be copied back. Static findings cover only the task host.
- `native` runs `silk task` with inherited terminal and environment in a fresh
  copy of the verified repository. A server can print its address and stay in
  the foreground. **All code runs as you**, including configuration, downloaded
  tools and children. It can modify files anywhere you can, read secrets and
  use the network. Temporary project cleanup cannot undo these effects.
  Do not combine native mode with individual resource requests.

The manifest requests a mode. It never authorizes it. For an existing project,
use `--build` or `--native` before the task name to request that mode explicitly.
A failed sandbox never switches to native execution. After reviewing a tool
with a registered `serve` task, request native execution with this command.

```sh
silk x --native github:owner/tools@1.2.0 serve -- --port 3000
```

Type `allow all` for one native run, `remember all` for subsequent matching runs
or press Enter to decline. `--allow-all` explicitly selects unrestricted native
execution once without prompting. Use it only for code you already trust.
It cannot be requested from a manifest or used with CI or `--update`.
`--offline` controls Git resolution only. Native tasks can still use the network.

`--deny-all` refuses build and native requests after printing the subject.
CI ignores saved approvals. An external policy for either mode must pin that
subject and set `mode = "build"` or `mode = "native"` under `[allow]`.
A native policy grants unrestricted execution. Use an isolated CI worker and
keep policies under your control.

## Request and grant access

An isolated or build task can declare the following in `silk.toml`.

```toml
[package]
name = "tools"
version = "1.2.0"

[tasks.format]
about = "Format source files"
read = ["src/"]
create = ["formatted/"]
env = ["NO_COLOR"]
```

Before execution, review the pinned source, static findings for the whole task
host including configuration, and the author's requests. Dynamic task registration
limits precision. Choose once, remember, edit or deny. With no declaration the
maximum is empty. A remembered grant binds the caller directory, origin, revision,
snapshot digest, path, task, arguments, mode, compiler, stdlib and runner.
Sandboxed approvals also bind the host executable and evidence. Native approval
does not pin tools or dependencies downloaded at run time. Environment values are never stored. Use
`silk permissions --list` and `silk permissions --revoke DIGEST` to manage grants.

An external policy can grant a subset. Copy the printed subject digest for the
exact invocation. Keep this policy under the caller's control.

```toml
subject = "replace with the 64 hex digits printed during review"
[allow]
read = ["src/"]
create = ["formatted/"]
env = ["NO_COLOR"]
```

The task sees a read-only snapshot at `/work/src` and writes to `/out`. After
success the supervisor checks the staged tree and copies new regular files only
to `formatted/`. One-time interactive grants require a final copy confirmation. Remembering a create grant also approves later copies. A conflict can leave
earlier new files in place. Links, traversal and selected sensitive paths are
rejected. Review entire subtrees for secrets before granting access. Code can
print any granted data or embed it in generated files. Never automatically
execute task output. CPU, address space, individual files and elapsed time have
limits. Aggregate disk consumption, side channels and kernel vulnerabilities
remain risks. The sandbox has not undergone independent security review.

For an unfamiliar local project try `silk task --sandbox greet --name Ada`.
The same first option works with `run`, `build`, `plan` and `test`. This mode
copies non-hidden Silk sources and manifests, excluding build and node_modules
directories, into a disposable offline project. It allows build subprocesses in
the namespace. It discards changes and build products. Additional data files,
Git dependencies, import policy checks inside the guest and external
build tools are unavailable.

## Releases and dependency selection

`silk --version --json` reports the release version, ID, commit and host target.
Unstamped builds identify themselves as `0.1.0-dev.0+local`. Published main builds
use `MAJOR.MINOR.PATCH-dev.COUNT+gSHORTSHA`. The version line lives in
[release.silk](../compiler/src/lang/release.silk). The release workflow verifies
both targets before publishing the version index. Use `sh install.sh --version VERSION`
for an exact published version or `--release COUNT-HASH` for a historical ID.
Archive checksums come from the HTTPS index. There is no independent index
signature or automatic toolchain switching.

```toml
[package]
name = "viewer"
version = "1.3.0"
silk = "^0.1.0-dev.0"

[dependencies]
codec = { git = "github:owner/codec", version = "^1.2.0" }
theme = { path = "../theme", version = "1.0.0" }
```

Versions are optional. Requirements use `std.semver` npm ranges. Prereleases
need an explicit prerelease comparator on the same version core. A compiler
mismatch fails before project configuration. Local paths remain mutable.
Git takes one of `rev` or `version`. The highest compatible `vVERSION` tag
(or `path/vVERSION` for a subdirectory) must agree with the selected manifest.
Build metadata ties require a full commit. Active imports determine resolution.
The solver retries up to 32 choices for conflicting ranges of the same origin
and subdirectory. Existing locks take precedence. Conflicting package names
across origins are errors. The project lock uses owner and dependency alias
across targets. Commit `silk.lock`. Use `silk update codec` for an explicit
upgrade: it takes the newest release that all users of that source accept, and
gives it to all of them. A dependency of another package is `owner.alias`. Use `--locked` to forbid new selections and `--offline` to forbid fetches.

A first HTTPS dependency used by an ordinary build requires `silk trust DIGEST`.
Review the source first. This authorizes unrestricted local use in this project.
Local paths and local Git repositories are trusted inputs. Replaying a generated
request rechecks recorded source receipts offline. A policy-bearing request
also needs the policy manifest. Only replay trusted requests.

## Check an import

```silk
import codec { decode } with { host: none }
import codec { load } with { host: [fs.read, env.read("NO_COLOR")] }
```

Use a single-line suffix on selective imports. Each binding keeps its limit.
An independent consumer ceiling can live in `silk.toml`.

```toml
[policy.imports.codec]
decode = []
load = ["fs.read"]
```

The example policy rejects the environment read even if the source permits it.
Neither source nor manifest grants execution privileges. Run the following
commands in a trusted project without a task file, or select a frozen request
for a task-owned target.

```sh
silk permissions --why
silk permissions --json > before.json
silk permissions --diff before.json --strict
silk permissions --request .silk-cache/requests/request.json --target viewer
silk permissions src/example.silk
```

Reports distinguish entry calls from individual bindings. The compiler caches
lowered call evidence with module fragments. The supervisor rechecks ceilings
on cached summaries. Editor hover can show the last report for that buffer.
Refresh after dependency changes. Direct literal paths and variable names may
be identified. Dynamic arguments, indirect calls, generics and providers can
lose precision. `--strict` rejects reported unknown or opaque operations and
unresolved resource arguments. Unsafe modules, foreign inputs and unrecognized
calls can yield conservative findings. The standard API map covers selected
calls and omits implicit runtime behavior. A clean report does not prove purity.
Use isolation even when an import has an empty ceiling.

The two offline integration runners under `tools/test-package-*.silk`
document their build commands. They exercise package selection, policy
checks, isolated tasks and native approval. See the [design and prior art](versions-tasks-and-permissions.md)
for the longer-term goals and release criteria.
