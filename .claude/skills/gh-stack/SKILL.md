---
name: gh-stack
description: >
  Manages stacked PRs and splits multi-part work into reviewable branches with gh-stack.
  Use for stack creation, viewing, edits, push, submit, sync, rebase, merge, or checkout;
  when asked to split or isolate work for review; whenever a user mentions a stack,
  branch layers, dependent PRs, or gh stack; or when a stack is checked out.
metadata:
  author: github
  version: "0.2.0"
---

# gh-stack

`gh stack <command> --help` is authoritative for flags, arguments, and stack direction.
`gh stack help <command>` does **not** work: it prints the top-level help.

## Setup

In cloud sessions the SessionStart hook builds `gh stack` from `.claude/gh-stack/install.sh` with
`rest-api.patch`, a REST port. The first `gh stack` call in a new session can wait about a minute
for the build to finish; this is not a hang. That build differs from upstream:

- Merge queue entries are not visible, and with no method flag `merge` uses merge, then squash,
  then rebase, whichever the repo allows first (not your last-used method).
- `submit --auto` creates draft PRs with generated titles. When the generated title or body is not
  right, set it with `gh api -X PATCH repos/{owner}/{repo}/pulls/N` or the GitHub MCP tools; pass
  `--open` to create them ready for review.

Once per clone (`init` does not enable rerere without a TTY):

```bash
git config rerere.enabled true
git config remote.pushDefault origin   # only with more than one remote
```

## Non-interactive use

Under a TTY many commands open a prompt or TUI and block, so always pass the non-interactive form.
With several remotes, set `remote.pushDefault`; `checkout` and `trunk` have no `--remote` flag.

| Always run | Never run |
|---|---|
| `gh stack view --json` | bare `view` |
| `gh stack submit --auto` | bare `submit` |
| `gh stack merge <target> --yes` | `gh pr merge` (cannot merge a stack) |
| `gh stack init <branch>...` | bare `init` |
| `gh stack add -m <msg> <branch>` or `add <branch>` | bare `add`; `-A`/`-u` without `-m` |
| `gh stack checkout <target>` | bare `checkout` |
| `gh stack up` / `down` / `top` / `bottom` | `switch`, `modify` |

## Branch placement

- **Starting multi-part work:** create the stack before writing files. Do not implement every
  concern on trunk and split it later. Put one dependent concern in each layer, bottom to top.
- **Editing an existing stack:** check out the layer that owns the change before editing. Never
  commit a lower layer's concern on the current top branch. Run `gh stack view --json`; if
  ownership is unclear, inspect `git log --all -- <path>`. Then check out the owner, edit, commit,
  rebase upstack, and return to top.

```bash
gh stack down                   # or: gh stack checkout api
git add ... && git commit -m "Add get-user endpoint"
gh stack rebase --upstack       # replay every branch above onto the change
gh stack top
gh stack push
```

## Merging

```bash
gh stack merge 42 --yes          # PR #42 plus every unmerged PR below it
gh stack merge 7 --yes           # every unmerged PR in stack #7
```

The merge is all-or-nothing: if any PR in the set cannot merge, none do. Only open and non-draft
state is checked first. A merge queue on the base takes over: the stack is queued, the queue picks
the method, and queued PRs may land in separate groups.

## Reading state

`gh stack view --json` writes JSON to stdout; status messages go to stderr, so branch on exit codes,
not on stderr. Exception: `sync` exits 0 even when it aborts on divergence; it prints `Sync aborted`
to stderr, so check for that after every `sync` (see `references/troubleshooting.md`). A branch's
`base` is the saved SHA of the parent it last contained, possibly older than the parent's tip; `needsRebase` is true when the parent's tip is no longer its ancestor.

## Exit codes

| Code | Meaning | Recovery |
|---|---|---|
| 1 | Generic error | Read stderr |
| 2 | Not in a stack | `gh stack init` or `gh stack checkout <target>` |
| 3 | Rebase conflict | `references/troubleshooting.md` |
| 4 | GitHub API failure | Check `gh auth status`, retry |
| 5 | Invalid arguments | Fix the invocation |
| 6 | Disambiguation required | `references/troubleshooting.md` |
| 7 | Rebase already in progress | `gh stack rebase --continue` or `--abort` |
| 8 | Stack file locked | `references/troubleshooting.md` |
| 9 | Stacked PRs unavailable | Not enabled on the repository; tell the user |
| 10 | Modify recovery required | `gh stack modify --abort` |

## More detail

Open the reference whose trigger matches the task:

- `references/stack-design.md`: before creating a stack, when deciding how many layers to use, what
  belongs in each one, or whether work belongs in a new stack.
- `references/commands.md`: when a command fails unexpectedly or you need behavior `--help` omits.
- `references/troubleshooting.md`: on a rebase conflict, after a squash merge, when `sync` prints
  `Sync aborted`, or when restructuring a stack.
