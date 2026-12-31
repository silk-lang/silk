# Inline route lists and the next HTTP API changes

## Implementation

See the [follow-up plan](http-api-roadmap.md) for the eight remaining areas, delivery order and acceptance checks.

The [starter](../examples/http/main.silk) uses the inline list below. [The HTTP guide](../examples/http/README.md) shows the implemented APIs, ownership rules and commands. The original design follows for reference. Its proposed names and starting limitations describe the earlier implementation.

| Area | Implemented API |
| --- | --- |
| Slice literals | Runtime positional lists borrow an inferred array. Constant, mutable and keyed initializers keep their [existing constraints](invariants.md). |
| Status schemas | [Create](../examples/http/contract.silk) uses `Api.errors(Api.cases<CreateError>({ .Invalid = 422, .Conflict = 409 }))`. Each payload provides `schema()`. |
| Representations | [Media](../stdlib/http/api/media.silk) and [contract fixtures](../examples/http/api.silk) cover negotiated responses, typed singleton headers, raw bodies and multipart rules. |
| Server transport | [Producer](../stdlib/http/stream.silk) supports synchronous pulls and asynchronous wake permits. [Options.consume](../stdlib/http/serve_types.silk) selects incremental sinks on both HTTP versions. |
| Streaming contracts | [Feeds](../examples/http/feeds.silk), [server](../examples/http/streams.silk) and [client](../examples/http/stream_client.silk) share byte, NDJSON and single-data-line SSE descriptions. The owning HTTP/1.1 reader closes its connection on cancellation. |

### Local checks

On Linux x86-64, the 17-line starter built with Direct and LLVM. A Direct optimized build produced a 447,576-byte executable. The existing counting harness observed zero application allocator calls in 1,000 in-process health requests. A loopback HTTP/2 check paused a 4 MiB download at an 8 KiB window, completed other requests and resumed the full download, both with and without TLS. In one optimized cleartext run, Linux reported a peak resident set of 1,176 KiB before the download and 1,384 KiB both while paused and at completion. This measurement includes the entire server process.

## Original proposal

## 1. Let the expected slice type supply the element type

The goal is to make the [small server](../examples/http/main.silk) read like this.

```silk
fn main() -> i32 {
  return Web.run(3000, {
    Web.text("/health", "ok"),
    Web.get("/api/hello/:name", hello),
    Web.ws("/ws", Web.echo()),
    Web.files("/", "public"),
  })
}
```

**Verified starting point.** The same program compiles and serves requests today with `Web.run(3000, [_]Web.Route { ... })`. No local binding or explicit slice is necessary. The shorter form above produces `C0148`. Making route helpers `const fn` still left the callback route failing in a scratch experiment and would leave runtime state unresolved.

### Language rule

When an ordinary positional list has an expected read-only slice type `&[T]` and needs runtime evaluation, give it the semantics of `[_]T { ... }` converted to that slice. Apply the rule to arguments, local initializers and nested fields once the expected type is known. Use the same rule for the equivalent read-only slice spelling. An untyped list still needs enough context to determine `T`.

| Case | Expected behavior |
| --- | --- |
| Empty list or a list already representable as a constant slice | Preserve existing zero-length or static representation, lifetime and compile-time behavior. |
| Runtime or mixed list | Evaluate each element once, in source order. Materialize a fixed-size array in the current frame. Use ordinary array borrowing, moves and cleanup. No hidden heap allocation. |
| Local `const s: &[i32] = { x, y }` | Allow runtime inputs. Keep the backing array alive for valid uses of the binding, as for an explicitly typed temporary array. |
| Return, store, capture or suspend with a borrowed result | Apply the same escape rules as an explicit temporary. Reject a reference that would outlive the backing storage or a borrowed element. Keep the diagnostic at the source expression. |
| Global, static or other constant-required initializer | Preserve constant evaluation. Keep `C0148` for runtime values in these contexts. |
| Nonempty list for a mutable slice | Keep `V0105`. Require an explicit mutable array. Named `ptr` and `len` fields retain their existing unsafe rules. |
| Enum-keyed lists, grouped keys or defaults | Preserve their current constant-only expansion. Replaying a runtime expression for multiple keys needs its own semantics. |

### Compiler work

1. In [parseSliceInitializer](../compiler/src/lang/parser/unit.silk), separate “must be constant” from “can be folded”. The positional branch currently forces constant checking in `parseMemberInitializer`. Preserve the caller's constant requirement, normal assignment diagnostics and the existing evaluator's ability to fold constant calls, addresses and aggregates. Parse each source element once. Retain typed initializers even for scalar elements. Count entries independently of the number of successful folds so a runtime first element cannot shift later indices.
2. Preserve `StaticVal` and its borrow metadata when the whole list folds. Otherwise build the same typed array `CompoundLit` as the explicit working example. Reuse [maybeCoerceToSlice](../compiler/src/lang/parser/core.silk) to construct `SlicePack`. Keep element spans, type qualifiers and brand checks. A real type error must stay an error. Avoid retrying the parser or adding an HTTP-specific conversion.
3. Compare the generated tree and lifetime behavior with the explicit array. Audit [temporary borrowing and loop slots](../compiler/src/lang/borrow_check/lower.silk) and [slice lowering](../compiler/src/lang/lower_ssa/silk_features.silk). Verify element loans, partial initialization on `try`, exactly-once drops and reuse across loop iterations. Reuse the existing representation across Direct and LLVM. Change lowering only where the comparison exposes a gap.
4. Update the [slice invariant](invariants.md) and the two runtime-list rejection cases in [the compiler suite](../compiler/src/lang/tests/mod.silk). Retain the static and mutable negatives. Extend the existing temporary-escape tests with the inferred spelling. Exercise a mixed list with observable evaluation order and a borrowed route such as `binding.route()`. Verify constant tables and enum-keyed schema declarations still fold.
5. After the supported compiler can build the syntax, simplify the starter and guide. Keep the explicit spelling in the migration note for older compilers. Check the normal self-host build and both backends before using the syntax in compiler sources.

**Exit check.** The exact server above runs unchanged, as does a server using a local service binding. A function returning a slice of runtime locals fails borrow checking. An all-constant table still works in static storage. Explicit and inferred runtime arrays have equivalent allocation and drop behavior.

## 2. Give each status its own response schema

Start with a single contract that the [server](../stdlib/http/api/server.silk), [client](../stdlib/http/api/client.silk), [in-memory transport](../stdlib/http/api/testing.silk) and [OpenAPI builder](../stdlib/http/api/openapi.silk) all consume. Today's `Api.alternatives` selects several statuses for one error record. Preserve that API and add a typed mapping for different error records.

```silk
// Proposed. Each variant carries its own record.
enum CreateError { Conflict(Conflict), Invalid(InvalidInput) }

const Create = Api.post("create", "/users")
  |> Api.payload(NewUserSchema)
  |> Api.success(201, UserSchema)
  |> Api.errors<CreateError>({
    .Conflict = Api.failureCase(409, ConflictSchema),
    .Invalid = Api.failureCase(422, InvalidInputSchema),
  })
```

- Prototype the keyed mapping first. Check that each schema matches its variant payload and that every variant is mapped once. Use compile-time reflection to specialize encode/decode functions while types are known. If the keyed builder cannot retain heterogeneous schemas, use typed per-case combinators with the same checks. Keep casts and string lookups out of application handlers.
- Use a shared response description keyed by status and normalized media type. Reject ambiguous pairs, impossible bodies for 204/205 and missing mappings before listening. Keep existing single-schema endpoints source-compatible. Use the same description for success, declared failure and response headers.
- Encode just the selected payload on the wire. For example, a 409 can contain an existing user ID while a 422 contains a field and message. The client reconstructs the matching enum variant from status and media type. Preserve separate errors for transport, unexpected status, wrong media type, malformed payload and framework problems. Validate before committing headers.
- Generate separate OpenAPI responses and stable component names for each case. Support multiple media types under one status. Reuse the wire schema exporter and document runtime-only constraints accurately.

**Exit check.** Extend the [users contract](../examples/http/contract.silk) with distinct 409 and 422 payloads. Round-trip each through the same client, inspect one independent wire fixture and reject a body for the wrong case. Verify the documented component references and maintain coverage of the older shared-error form.

## 3. Share body formats and response headers

Build on the status mapping. Start with bounded bodies so this work can ship independently of changes to the network loop.

| Format | Contract behavior |
| --- | --- |
| JSON and URL-encoded forms | Move the current codecs behind the common representation interface. Keep `Api.payload` and `Api.form` as shortcuts. |
| Text and bytes | Add explicit UTF-8 text and opaque byte codecs for inputs and results, including declared errors. Support an explicit content type and byte limit. Preserve empty bodies and arbitrary binary data. |
| Multipart | Describe named fields, optional or repeated parts, file content types and count and byte limits. Adapt [the multipart parser](../stdlib/http/multipart.silk) and add a matching client encoder. Treat filenames as metadata. Reject duplicate singleton parts and invalid boundaries. |
| Headers | Keep fixed `Api.responseHeaders`. Add typed, per-status response headers with wire aliases, optional values and an explicit repetition policy. Validate names and values before sending. Leave framing fields to the transport. |

Define how each representation validates, encodes, decodes and describes its wire format. Use one default request format and response format per case. For negotiated alternatives, honor `Accept`, emit `Vary: Accept` and return 406 if no offered format is acceptable. Distinguish malformed data (400), size limits (413) and unsupported request media types (415).

Extend the owning client response beyond `JsonDoc` to hold raw bytes and selected headers as needed. Keep borrowed views valid across pool reuse. Provide an explicit copy into caller-owned storage for longer-lived data. Document request bodies, multipart encodings, response headers and binary content in OpenAPI 3.1.

**Exit check.** Round-trip a file containing zero bytes, a text response and a typed `Location` header. Check that mismatched content types, invalid UTF-8, duplicates and oversize parts fail before handler invocation. Keep existing JSON contracts and ordinary routes working unchanged.

## 4. Let a producer wait without blocking a worker

The current [Producer](../stdlib/http/stream.silk) both pulls data and writes HTTP/1.1 chunk framing. Separate production, representation formatting and transport framing. Keep existing synchronous callbacks as adapters.

1. Introduce explicit outcomes for a ready piece, pending work, end and failure. Bytes, NDJSON and SSE produce representation bytes. HTTP/1.1 adds chunks and a final terminator in its own writer. Preserve HEAD suppression. Never interpret an empty piece as a wakeup.
2. Give pending producers a bounded wake mechanism integrated with the [server loop](../stdlib/http/serve_loop.silk). Reuse the generation and notification design in [deferred replies](../stdlib/http/serve_later.silk). A deferred reply completes once, while a producer may wake repeatedly. Handle wake-before-park, coalesced notifications and stale tokens after connection reuse. Keep producer state on the worker. Cross threads only with owned, shareable data.
3. Stop polling while the socket or stream lacks output capacity. Bound queued bytes per stream and connection. Limit work per turn so unrelated requests continue. Define idle and write deadlines separately. A producer waiting for its next event has different timeout needs from a peer that stopped reading.
4. Define cancellation on disconnect, timeout and shutdown. Run finalization exactly once, distinguishing normal production from cancellation. Before headers, failures can become problem responses. After commitment, abort the affected transfer. Document the point at which headers are committed.

**Exit check.** A delayed SSE producer can stay idle without spinning while `/health` responds on the same worker. Resume it from another thread, disconnect while pending, and confirm that a late wake cannot affect a new connection. Reuse [the HTTP server fixtures](../stdlib/http/serve_tests.silk) for ordering and backpressure.

## 5. Stream both directions over HTTP/2

Extend [the HTTP/2 session](../stdlib/http/serve_http2.silk) after the transport-independent producer exists. Leave buffered handlers as the default.

- **Output.** Store the producer and unsent piece on each active stream. Adapt `answer` and `sendBodies` to send HEADERS followed by DATA within both connection and stream credit and the peer's frame limit. Do not add HTTP/1 chunk framing. Retain partial pieces, rotate fairly and emit END_STREAM once. Keep existing held-file and deferred responses working.
- **Input.** Replace the HTTP/1-specific selector dependency with a borrowed, protocol-neutral request head and an adapter for existing `Options.upload` users. Select the sink on initial headers, feed DATA incrementally, and finish on end-of-stream or trailers, including empty uploads. Account for cumulative decoded bytes even after buffers are released. Release receive credit as the sink consumes data. Bound stalled sinks without starving other streams.
- **Policy.** Give protected upload routes a header-only authorization step before accepting application data. Share the result with final dispatch so guards and side effects run once. Keep the existing early raw selector explicitly opt-in. Apply limits and cancellation before any irreversible application work.
- **Isolation.** On reset, deadline or producer failure after headers, release that stream's resources and pending notifications. Preserve unrelated streams. Integrate graceful shutdown and GOAWAY with the existing drain path. Keep WebSocket upgrades on HTTP/1.1 as a separate protocol feature.

**Exit check.** On one HTTP/2 connection, stall one stream's send window, complete a second request, then resume the first. Exercise a fragmented upload with trailers, a limit crossing, a reset while pending and TLS negotiation. Reuse [TLS server fixtures](../stdlib/http/serve_tls_tests.silk). Confirm that ordinary buffered traffic still passes.

## 6. Expose streaming through typed contracts

After the format and transport work, add opt-in contract representations for byte streams, NDJSON records and SSE events. Bind incremental upload sinks and response producers to the same route policy and endpoint descriptions. Decode each record with its schema and cap record size independently of total transfer size. For multipart streaming, retain a bounded boundary overlap and stream file parts to a sink.

A streaming client needs an owning, cancellable reader and incremental transport support. Keep the buffered client for finite bodies. Define when a borrowed piece expires, how callers copy it, and how cancellation releases the connection or resets a stream. Test record decoding with fragmented input in memory and use real sockets for flow control. Document the media type and item schema separately from event timing and cancellation.

**Exit check.** A typed client can read the first validated event before the server finishes, cancel without leaking a worker, and continue using the pool. A later invalid record is surfaced as a stream error after earlier valid records have been delivered.

## Delivery order and compatibility

Ship the slice change first. The contract changes in steps 2–3 and transport changes in steps 4–5 can proceed independently. Step 6 joins them. Each change includes its focused tests, guide update and runnable example. Keep the low-level HTTP API, explicit arrays, synchronous producers and existing contracts supported throughout. Measure allocations on ordinary routes, peak buffered bytes under slow readers and progress of unrelated streams. Use existing test jobs and fixtures.
