# Running CI on a branch

Selfhost CI (`.github/workflows/selfhost.yml`) runs on every push to a pull request into `main`; a
newer push cancels the PR's older run. A branch without a pull request into `main`, such as the
head of a stack, runs it only when someone dispatches the workflow on that branch (below).

A pull request's run must finish in under 20 minutes. A draft pull request skips the release
archives (`release-cross.yml`); marking it ready runs them on the same head, and GitHub refuses to
merge a draft. A ready pull request checks each target's sensitive subset of the corpus and a sample
of the flow walk; publishing runs, and dispatches with `full` left on, check everything.

Every check is a task or test of the `ci` package (`ci/`), built and run by the pinned seed, so a
compiler under test never builds its own judge; workflow steps are one-line task invocations. The
`Preflight` job runs beside the N1 build and needs no compiler from the commit: it runs the static
checks of the checkout, the `ci` package's tests and the formatter safety gate, and cancels the run
when one fails. Run the same static checks before pushing:

```sh
"$SILK_SEED" task --manifest-path ci/silk.toml --stdlib stdlib --progress never preflight
```

After changing a standard-library doc comment, regenerate `reference/stdlib` with N1 or an
installed silk (`silk doc-reference --stdlib-root stdlib --output reference/stdlib`); CI checks it.

A push to `main` does not run the gate: the merged PR already passed it. Main runs the gate only to
publish (the nightly dev release, a dispatched release, or the merge of the stable release PR).

Every check must name the regression it catches and be the only check that catches it. Before
adding one, find the existing check that would turn red first; if there is one, do not add it.

The managed release PR (`release/compiler-stable`) is refreshed after every main push but not
verified. Merging it runs every gate on `main` before publishing, so dispatch the workflow on it
only when you want a verdict ahead of the merge.

## Dispatching a run

Before you trigger:

- Commit and push everything. The run tests the branch head as pushed.
- Merge `main` into the branch first when the run is meant to gate the merge. The run tests the
  branch head, not a merge with `main`.
- In a stack, trigger only the head of the stack.

## Trigger

REST through `gh api` (GraphQL `gh pr` commands are blocked in cloud sessions):

```sh
gh api -X POST repos/silk-lang/silk/actions/workflows/selfhost.yml/dispatches \
  -f ref=<branch> -f 'inputs[release]=none'
```

A dispatch checks every target's whole corpus and flow walk by default; add
`-F 'inputs[full]=false'` to run what a ready pull request runs.

It prints nothing on success (HTTP 204). With the GitHub MCP server, call `actions_run_trigger`
with `method: run_workflow`, `owner: silk-lang`, `repo: silk`,
`workflow_id: selfhost.yml`, `ref: <branch>` and `inputs: {"release": "none"}` (add `"full": false`
for the pull-request subset).

Never pass `release: dev` or `release: stable` on a branch; those modes only apply on `main`.

## Find the run

```sh
gh api "repos/silk-lang/silk/actions/workflows/selfhost.yml/runs?branch=<branch>&event=workflow_dispatch&per_page=1" \
  --jq '.workflow_runs[0] | {id, head_sha, status, conclusion, html_url}'
```

The run's checks attach to the branch head commit, so they show on the pull request. The merge gate
is `Focused Linux Silk` passing on the PR's exact head. A new push needs a new dispatch; an older
run's verdict does not carry over. Dispatching again on the same branch queues behind the current
run instead of cancelling it, so cancel a run you no longer need:

```sh
gh api -X POST repos/silk-lang/silk/actions/runs/<run id>/cancel
```

## Release archives

Every release archive is built on Linux. Selfhost invokes `release-cross.yml` with N1 and the
immutable source snapshot. Its `cross-<target>` jobs run the ci package's `release build` task with
N1, one job per target (`x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`, `aarch64-apple-darwin`,
`x86_64-apple-darwin`, `x86_64-pc-windows-msvc`), with no SDK or sysroot: Linux and macOS links use
Silk's own glibc and libSystem stubs, Windows links its own import libraries. On publishing runs
the `compiler-profile` job trains a profile first and every compiler but Windows is optimized by
it; pull requests build without a profile. The job packs `silk-<version>-<target>.tar.gz` (a ZIP
for Windows) with the `ci` package's `pack archive` task, which the pinned seed builds.

Each target's runner then only verifies, with the ci package's `release check` task, which the
pinned seed for that runner runs: the archive's compiler emits its own IR, which must be the IR
N1 emitted on Linux. Apple Silicon and Windows also rebuild the silk tool, which must be the
archive's bytes: that one link proves the link is deterministic and takes nothing from the host. A
difference is a determinism bug in the compiler or its link: fix it, never compare around it. The
runner then smokes the archive and runs the corpus. A full run has the release compiler build
the corpus on Apple Silicon, Windows and aarch64 Linux; otherwise Apple Silicon and Windows run the
self-contained cases cross-built on Linux beside the release build and build natively only the
cases that need the target's headers or libraries. Intel macOS always runs a corpus cross-built on
Linux, because its runner is slow and its libSystem stubs differ from Apple Silicon's. Each target's
check waits only for its own archive. The Windows
cross job also builds the Windows fixtures with N1 (`windows build`, which checks each image's
DLL imports), and the Windows runner runs them, the release compiler's response-file links, the
tool's mapped-image self-update, the ZIP and `install.ps1` against a local stand-in for the
releases API (`windows verify`, which the Windows seed runs). Publication signs (`pack sign`) and
publishes (`publication publish`) the cross-built archives only after every verification passes; each
target's receipt and seed candidate come from its verification.

CI uses the x86-64 Linux seed to cross-build every target. Developers building from source use
the seed for their host. A seed update copies the verified release's `native-seed.json`, which
records the compiler and checksum for each supported host.
The installers do not read it: they trust the archive's minisign signature.
