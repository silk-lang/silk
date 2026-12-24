# Composing effects in Silk

An effect describes work. Calling an `effect fn` captures its arguments. The body runs when the caller uses `run`. A function can take an effect and return a new one, so a library can change what happens when a task fails or supply one of its dependencies.

```silk
effect fn fetch() -> i32 ! NetworkError, DecodeError ? HttpClient
```

Read the signature left to right. A successful call returns an integer. A failure carries either a network error or a decoding error. The task needs an HTTP client. List additional services after `?` with commas. Order and duplicates do not affect the identity of either row.

## Handle a domain

Use a tagged enum for cases callers usually handle together. Use a separate entry when a caller needs to recover independently. Adding a new network case can affect exhaustive matches on `NetworkError` without changing the row.

```silk
effect fn load() -> i32 ! DecodeError ? HttpClient {
  return run fetch() |> Effect.catch<NetworkError>(|err| 0)
}
```

A successful result and a decoding failure both bypass the handler. The handler sees a complete `NetworkError` and returns a replacement integer. A handler can also return an effect, which runs only on that failure. Its errors and services become part of the result. If it re-fails on every network case except a timeout, the output still includes the entire `NetworkError` domain. Use a regular `match` inside the handler to make this decision.

A named function must declare every failure it can propagate. Inline `effect { ... }` blocks collect the domains of `fail`, `run` and `try`. `Effect.flatMap` merges the two steps' domains and services. `Effect.mapErr` translates the entire error value. `Effect.catchAll` handles every typed failure. Interruption remains a separate outcome.

## Write a higher-order effect

The [runnable example](../examples/effect_rows/main.silk) imports the following function from [a separate module](../examples/effect_rows/api.silk). The caller chooses both computations. An effect runs only once, and a closure cannot give a captured effect away because it may be called again. So the fallback is a factory, which the handler calls after a failure.

```silk
pub effect fn onNetwork<T, !E, ?R, !F, ?S>(
  task: Effect<T ! NetworkError, E ? R>,
  fallback: fn() -> Effect<T ! F ? S>
) -> T ! E, F ? R, S {
  return run task |> Effect.catch<NetworkError>(|err| fallback())
}
```

The first input must contain `NetworkError`. The compiler binds `E` to the remaining domains and `R` to all services. It binds `F` and `S` to the rows of the fallback's effect. Each can be empty. The return type combines the leftovers with the fallback's requirements and failures. A network error from the fallback escapes directly.

Each input row can have at most one unknown remainder. A repeated variable must bind to the same set. Service and failure variables are distinct from ordinary type parameters. A library cannot erase an unhandled failure by omitting it from its signature.

## Supply services

```silk
import std.effects { with }

effect fn load(client: &mut Client, store: &mut Store) -> i32 ! CacheError, DecodeError {
  var resilient = onNetwork(fetch(), || cached())
  var ready = resilient |> with(client) |> with(store)
  return run ready
}
```

| Value | Possible failures | Required services |
| --- | --- | --- |
| `fetch()` | NetworkError, DecodeError | HttpClient |
| `cached()` | CacheError | Cache |
| `resilient` | CacheError, DecodeError | HttpClient, Cache |
| `ready` | CacheError, DecodeError | none |

Hover over `resilient` and `ready` in the example to see their inferred types. The provider must live until the returned effect finishes. To select one of several interfaces implemented by a provider, pass a typed `&mut dyn HttpClient` reference or use `Effect.provide<HttpClient>`. For branded services use the matching brand with `Effect.provide`. Parenthesize a user-defined pipeline when running it directly, as in `run (fetch() |> with(client))`.

Build the example from the repository root. Exit code zero means the success, fallback, decode failure and missing cache paths all behaved as expected.

```sh
build/release/silk --stdlib stdlib --root examples/effect_rows -o build/rows-demo examples/effect_rows/main.silk
build/rows-demo
```

## Materialize failures

`Effect.result()` produces an infallible effect that returns a `Result`. With multiple domains, use `Errors<A, B>` to name the tagged failure value outside a signature. Matching the outer domain leaves the inner enum intact.

```silk
var result: Result<i32, Errors<CacheError, DecodeError>> = run ready |> Effect.result()
match result {
  .Ok(value) => { return value },
  .Err(err) => {
    match err {
      .CacheError(_) => { return -2 },
      .DecodeError(_) => { return -1 },
    }
  },
}
```

A singleton uses the domain value directly. For domains without a unique simple name, prefer `Effect.catch<module.Domain>` over matching compiler-generated labels. An empty row has no failure value.

## Retry safely

[std.effects.retry](../stdlib/effects/mod.silk) takes a factory and the maximum number of additional attempts. The factory accepts a zero-based `u32` index and constructs a fresh fallible, value-producing effect on each attempt. Use it only for work that can safely repeat. A successful attempt stops immediately. The final failure propagates unchanged.

```silk
var pending = retry(|i| attempt(i), 2u32)
```

Captured resources must remain valid for the whole operation. A factory cannot return a task backed by its own expired stack frame. Keep the task's storage in the enclosing scope or use explicit effect allocation for escaping environments. See the [factory and I/O tests](../stdlib/effects/tests.silk).
