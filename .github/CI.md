# Running CI on a branch

What each job checks is described in the comments of `.github/workflows/selfhost.yml` (the
pull-request gate) and `.github/workflows/release-cross.yml` (the release archives).

Every check must name the regression it catches and be the only check that catches it.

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

It prints nothing on success (HTTP 204). With the GitHub MCP server, call `actions_run_trigger`
with `method: run_workflow`, `owner: silk-lang`, `repo: silk`,
`workflow_id: selfhost.yml`, `ref: <branch>` and `inputs: {"release": "none"}`.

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
