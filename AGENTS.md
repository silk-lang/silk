# Silk agent instructions

Checks enforce the mechanical rules; each failure says how to fix it. Run the static checks
(seconds) and the `ci` tests before pushing:

```bash
"$SILK_SEED" task --manifest-path ci/silk.toml --stdlib stdlib --progress never preflight
"$SILK_SEED" test --manifest-path ci/silk.toml --root src/tests.silk --stdlib stdlib
```

## Design

- Green-field: no API, behavior, format or artifact is a compatibility contract. Implement the clean
  design, update every caller, test, fixture and document in the same change, and delete what it
  supersedes: no shims, aliases, fallbacks or dual paths. One-shot rule: bookkeeping that only
  serves a later revision may sit behind a recorder that returns early in a one-shot build; it must
  not change what the compiler computes, and both modes need a test.
- Use `string` for text (names, messages, flags, versions, user-written paths) and byte slices only
  for data that is not text or may not be UTF-8. When callers also hold the value as host bytes,
  add a `...Bytes` twin, as `Path.join` and `Path.joinBytes` do.
- Doc comments follow `reference/documentation-style-guide.md`: each item's own comment carries
  every fact its user needs, because an editor shows only that comment.

## Minimal compiler privilege

Expose the smallest target-neutral `Intrinsic` primitive and build the public API in ordinary Silk;
never recognize a library declaration by its spelling. Use `service` for runtime-provided Effect
contracts and provider replacement, `interface` only for compile-time conformance.

## Tests

- Each test must be able to fail for a reason its neighbors cannot; otherwise delete it.
- Pick the cheapest tier: structured assertions for parser, typing, ownership, Effect and
  diagnostic claims (codes and spans, never message text); the static evaluator for compile-time
  execution; the shared native corpus for target-neutral runtime behavior; IR, object or C
  fixtures for lowering and ABI. No timing or byte-count assertions in correctness tests.

## Changes and pull requests

- A user-visible change gets a changeset from `silk change`: one line saying what changed for
  users. Add `## Migration` only when code built against the previous release must change, and give
  the concrete edit. Internal work needs none.
- Open a draft PR once there is a coherent commit, reuse it, and mark it ready when finished. If a
  check fails, fix the cause and report whether the failure predates the change. Do not rerun the
  CI-covered suite locally as handoff ceremony.

## Collaborative decision sessions

For a multi-decision interview or branching design process, publish a visible task plan of the
decision branches at the start, with exactly one in progress, and keep it current as answers change
the map. Before each decision question, include a compact checklist of the session state: `✅` done,
`🟡` current, `⬜` pending.
