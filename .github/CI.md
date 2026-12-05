# Running CI on a branch

What each job checks is described in the comments of `.github/workflows/selfhost.yml` (the
pull-request gate) and `.github/workflows/release-cross.yml` (the release archives).

Every check must name the regression it catches and be the only check that catches it. Before adding
one, find the existing check that would turn red first; if there is one, do not add it.

## Dispatching a run

Before you trigger:

- Commit and push everything. The run tests the branch head as pushed.
- Merge `main` into the branch first when the run is meant to gate the merge. The run tests the
  branch head, not a merge with `main`.
- In a stack, trigger only the head of the stack.

The managed release PR (`release/compiler-stable`) is not verified on refresh; merging it runs
every gate on `main`, so dispatch on it only for a verdict before the merge.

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

## Find the run

```sh
gh api "repos/silk-lang/silk/actions/workflows/selfhost.yml/runs?branch=<branch>&event=workflow_dispatch&per_page=1" \
  --jq '.workflow_runs[0] | {id, head_sha, status, conclusion, html_url}'
```

A new push needs a new dispatch; an older run's verdict does not carry over. Dispatching again on
the same branch queues behind the current run instead of cancelling it, so cancel a run you no
longer need:

```sh
gh api -X POST repos/silk-lang/silk/actions/runs/<run id>/cancel
```

## Release archives

When `release check` finds that an archive's compiler emits IR different from N1's, or that a
rebuilt silk tool differs from the archive's bytes, that is a determinism bug in the compiler or
its link: fix it, never compare around it.

A seed update copies the verified release's `native-seed.json` into `compiler/native-seed.json`; it
pins a compiler and checksum for each supported host. Developers building from source use the seed
for their host. The installers do not read it; they trust the archive's minisign signature.
