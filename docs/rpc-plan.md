# Typed RPC for Silk

Silk's [RPC module](../stdlib/rpc/mod.silk) shares schema-checked procedure declarations between a server and its clients. The [example guide](../examples/rpc/README.md) walks through a runnable server, a custom encoder and decoder, and an Effect client.

## What Effect does

The published [Effect 4.2.3 package](https://www.npmjs.com/package/effect/v/4.2.3) exports `effect/rpc` and marks the API unstable.

- [Rpc](https://unpkg.com/effect@4.2.3/src/rpc/Rpc.ts) describes a procedure's name, payload, success, error, middleware and metadata. [RpcGroup](https://unpkg.com/effect@4.2.3/src/rpc/RpcGroup.ts) collects procedures and types the handlers. [RpcClient](https://unpkg.com/effect@4.2.3/src/rpc/RpcClient.ts) derives calls from the group.
- [RpcServer.layerHttp](https://unpkg.com/effect@4.2.3/src/rpc/RpcServer.ts) registers a route on the existing HTTP router. Its default is a GET WebSocket upgrade. Setting `protocol: "http"` registers POST. The dispatcher also supports other protocols, including stdio and workers. There is no requirement to define a REST endpoint per procedure.
- [RpcSerialization](https://unpkg.com/effect@4.2.3/src/rpc/RpcSerialization.ts) controls the wire format. Effect's native JSON, NDJSON and strict JSON-RPC are distinct. Strict JSON-RPC excludes Effect's stream chunks and control messages. [RpcTest.makeClient](https://unpkg.com/effect@4.2.3/src/rpc/RpcTest.ts) can skip the wire entirely.
- The server tracks in-flight requests, interrupts work on disconnect and supports concurrency limits. Acknowledgements depend on the transport. HTTP uses response flow control and has no client acknowledgement channel.

With a group and handlers already defined, the Effect mount looks like this.

```ts
import { Layer } from "effect"
import { RpcSerialization, RpcServer } from "effect/rpc"

const rpcRoutes = RpcServer.layerHttp({
  group: Users,
  path: "/rpc",
  protocol: "http"
}).pipe(
  Layer.provide(UsersLive),
  Layer.provide(RpcSerialization.layerJsonRpc({ strict: true }))
)
```

Silk makes the transport explicit. Its default is the named-parameter subset of [JSON-RPC 2.0](https://www.jsonrpc.org/specification). Interoperability checks used Effect 4.2.3 with strict JSON-RPC in both directions over HTTP. Silk's versioned streams and application-defined binary protocols are separate from Effect's native wire protocol.

## Implementation map

| Stage | Entry points | Behavior |
| --- | --- | --- |
| Shared declarations and dispatch | [Contracts](../stdlib/rpc/mod.silk), [bindings](../stdlib/rpc/server.silk), [values](../stdlib/rpc/values.silk) | Typed functions, borrowed services, context handlers and per-procedure schemas. The method table erases types after binding. |
| HTTP and clients | [Route adapters](../stdlib/rpc/http.silk), [client](../stdlib/rpc/client.silk), [wire](../stdlib/rpc/wire.silk) | POST on the existing router, retained replies, notifications and validation of IDs and outcomes. |
| Groups and slow work | [Executor](../stdlib/rpc/jobs.silk), [example dispatch](../examples/rpc/slow.silk), [policy and batch tests](../examples/rpc/tests.silk) | Prefixes, tagged errors, per-call authorization, observation, bounded batches, queue limits and cooperative cancellation. |
| WebSockets and server streams | [Socket client](../stdlib/rpc/socket.silk), [sources](../stdlib/rpc/streaming.silk), [reader](../stdlib/rpc/reader.silk) | Connection-scoped identity and active IDs, worker completions, NDJSON and packed streams, bounded credit and cancellation. |
| Discovery | [OpenRPC writer](../stdlib/rpc/openrpc.silk), [offline example](../examples/rpc/openrpc.silk) | Named parameters, descriptions, result and error schemas. Only JSON-RPC procedures can be exported. |

## Custom codecs

The [example binary protocol](../examples/rpc/packet.silk) assigns a numeric method ID and stores a version, message kind, request ID and error code in a fixed header. The handler uses the same [domain types](../examples/rpc/contract.silk) for JSON and binary requests.

```silk
const FastGet = Rpc.wire(GetUser, PacketV1)
  |> Rpc.payloadCodec(encodeLookup, decodeLookup)
```

The encoder writes to a bounded slice. The decoder reads only the payload. Validation runs on typed values in both directions. Supply a size callback for exact storage, or specialize one direction while keeping a compatible MessagePack representation in the other. A custom protocol is responsible for version checks and the envelope. Each route selects one protocol.

The [benchmark](../examples/rpc/bench.silk) separates request encoding from in-process dispatch. With reused buffers after warm-up, 10,000 example binary calls produced 190,000 request bytes and 290,000 response bytes with zero measured allocations or reallocations. Per call, the writer copied four request payload bytes and fourteen result payload bytes into the two envelopes. HTTP, socket and client reply costs are outside this measurement.

## JSON-RPC wire contract

```json
{"jsonrpc":"2.0","id":"r1","method":"users.get","params":{"id":1}}
{"jsonrpc":"2.0","id":"r2","method":"users.get","params":{"id":2}}
```

```json
{"jsonrpc":"2.0","id":"r1","result":{"id":1,"name":"Ada"}}
{"jsonrpc":"2.0","id":"r2","error":{"code":1001,"message":"User not found","data":{"id":2}}}
```

Each line above represents a separate HTTP message. A batch is a JSON array.

| Condition | Behavior |
| --- | --- |
| Valid call | Echo the ID and emit exactly one of `result` or `error`. Generate string IDs in Silk clients. Preserve integer, string and explicit null IDs on receipt. A missing ID on a valid request denotes a notification. |
| Envelope or input problem | Return parse error `-32700`, invalid request `-32600`, unknown method `-32601` or invalid params `-32602`. Use a null ID when the ID cannot be determined. Never call a handler on invalid input. |
| Declared failure | Use the contract's integer code and public message. Validate the payload against the failure schema and encode it as `error.data`. Reserve the JSON-RPC error range for the protocol. |
| Undeclared or invalid output | Return `-32603` with a safe message for recoverable internal failures. A remote unknown code must stay a client protocol error. |
| HTTP boundary | Use 200 for JSON-RPC replies. Keep authentication, body limits, media type and overload at the HTTP layer with 401/403, 413, 415 or 503. A valid notification gets no RPC response and an empty HTTP 204. |

## Scope and verification

The [Silk example tests](../examples/rpc/tests.silk) cover in-process dispatch, HTTP, schema enforcement, borrowed data, malformed messages, binary codecs, batches, authorization, stream events and discovery. The [live example](../examples/rpc/main.silk) also supports testing dispatch under load, socket reconnects and interleaved streams.

Worker deadlines are cooperative. The worker checks for disconnection and expiry before and after dispatch. Long handlers can call `ctx.cancelled()`. The asynchronous socket endpoint requires one nonempty string ID per request. Strict JSON-RPC routes keep stream events and control messages separate.

Native Effect wire compatibility, a catalog of binary protocols, stdio, worker transports, generated clients in other languages and bidirectional application streams remain outside this design. Use [the HTTP API](../examples/http/README.md) for resource URLs, HTTP status semantics and OpenAPI.
