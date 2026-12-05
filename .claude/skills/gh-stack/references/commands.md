# Command behavior

This file covers only behavior `--help` does not explain.

## Contents

- [init](#init)
- [add](#add)
- [submit](#submit)
- [view](#view)
- [checkout](#checkout)
- [Navigation](#navigation)

## init

`init` checks out the **last** branch in the list, so one call can lay down the whole chain:
`gh stack init auth api frontend`.

## add

- **Uncommitted changes carry over.** Without `-Am`, `add` does not touch the working tree, so
  staged and unstaged changes follow you onto the new branch. Commit or stash first for a clean
  layer.
- **`add -Am` commits in place when the current branch has no commits yet**, for example right
  after `init`, instead of creating a branch.
- `-A` and `-u` are mutually exclusive. Without `-m` either one opens an editor, so pass `-m`.

## submit

- **Not atomic.** If a later push is rejected, earlier pushes and PR updates stand. Fix the
  rejection and rerun the same command.
- **A fully merged stack cannot be extended.** When every PR in the stack is merged, `submit` forks
  the remaining unmerged branches into a **new** stack rooted at the trunk.
- With `--auto`, a single-commit branch takes the PR title and body from its commit subject and
  body; with several commits, the title comes from the branch name (hyphens and underscores become
  spaces).
- When stacked PRs are not enabled on the repository, `submit` exits **9**.

## view

`view` refreshes PR state from GitHub as a side effect, best-effort: it does not fail when the API
is unreachable.

## checkout

If a local stack already covers those branches with a different composition, `checkout` cannot be
forced past it. Run `gh stack unstack --local` first (this keeps the stack on GitHub), then retry.

## Navigation

With worktrees, navigation and explicit-target `checkout` take `--print-path`, which prints a
foreign owner's path instead of taking over its checkout. Success writes only the raw path to
stdout; errors leave stdout empty. Check the exit status before `cd`, and never `eval` the output.
