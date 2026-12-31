# Typed RPC on the Silk HTTP server

[The server](main.silk) serves a browser form, static files, JSON-RPC, binary calls,
streams and OpenRPC on one listener. Both peers import [the same contract](contract.silk).
You can start with a single POST route.

## Try it

From the repository root with a current Silk compiler on PATH, build the examples and
start the server from the directory containing `public/`.

```sh
mkdir -p build/rpc
for name in main client stream_client openrpc bench
do
  silk --stdlib stdlib --root examples/rpc -O2 examples/rpc/$name.silk -o build/rpc/$name
done
(cd examples/rpc && ../../build/rpc/main)
```

Open [the lookup form](http://127.0.0.1:3100/) or use a second terminal.

```sh
curl -sS http://127.0.0.1:3100/rpc -H 'Content-Type: application/json' \
  -d '{"jsonrpc":"2.0","method":"users.get","params":{"id":1},"id":"r1"}'
build/rpc/client
build/rpc/stream_client
```

ID 1 returns Ada. ID 2 produces a declared error with code 1001 and `data.id` of 2.
ID 0 fails validation before the handler runs.

## Share a procedure

```silk
import std.rpc as Rpc
import std.schema as S

pub struct Lookup { pub id: u32 }
pub struct User<'a> { pub id: u32, pub name: str<'a> }
pub struct Missing { pub id: u32 }

pub const GetUser = Rpc.method("get")
  |> Rpc.group("users")
  |> Rpc.payload(S.Struct<Lookup>({ .id = S.Int |> S.atLeast(1) }))
  |> Rpc.success(S.Struct<User>({ .name = S.String |> S.required() }))
  |> Rpc.failure(1001, "User not found", S.Struct<Missing>({}))
  |> Rpc.summary("Look up a user by ID")
```

Use `Rpc.Empty` for an omitted input or void result. For multiple declared failures,
use `Rpc.errors(Rpc.cases<Issue>({ .Disabled = { 2, "Disabled" }, .Absent = { 1, "Absent" } }))`.
Each variant carries a record with a `schema()` function. See [the service test](tests.silk)
for the enum and handler.

## Bind once and choose the routes

```silk
import contract { GetUser }
import service { findUser }
import std.rpc.server as Server
import std.rpc.http as Http
import std.http.web as Web

fn main() -> i32 {
  const get = Server.bind(GetUser, findUser)
  const users: &[Server.Method] = { get.method() }
  return Web.run(3100, {
    Web.text("/health", "ok"),
    Http.post("/rpc", users),
    Http.websocket("/rpc/ws", users),
    Web.files("/", "public"),
  })
}
```

[The handler](service.silk) takes `&Lookup` and returns `Result<User<'static>, Missing>`.
The bindings, method slice and any borrowed services must outlive the listener.
Add methods to the same slice. Invalid contracts, duplicate names and mixed protocols
fail when building the app. Use `get.handle(&ctx, &input)` for a direct unit test
or `std.http.api.testing.Local` to exercise validation and framing in process.

Use `Server.bindContext` for handlers taking `&Server.Context` before the input,
or `Server.bindWith` for a borrowed `Sync` service with a `handle` method.
To configure a table, create `var mount = Http.mount(users)`, set `mount.policy`,
then use `mount.post("/rpc")` or `mount.websocket("/rpc/ws")`.

- Apply `Web.protected` and configure the HTTP authentication policy for the route.
  The socket retains the authenticated identity from the upgrade.
- Set `mount.policy.authorize` to a function taking `&Server.Context` and returning
  `bool`. Check `ctx.method`, `ctx.principal` and verified `ctx.identity` on each call.
- Set `mount.policy.observe` to a function taking method name, elapsed nanoseconds
  and outcome code. Code 0 means success.
- Defaults allow 1 MiB per request and response and 32 entries per batch. Tune
  `maxRequest`, `maxResponse` and `maxBatch` alongside the HTTP body and socket
  message limits. These are wire limits. A serializer can use temporary memory.

## Call from Silk

Given a pool and allocator as in [client.silk](client.silk), in a function that
propagates `Rpc.Error` you can write

```silk
var client = Client.new(a, "http://127.0.0.1:3100/rpc", &mut transport)
const input: Lookup = { 1 }
var reply = try Client.call(&mut client, GetUser, &input)
var result = try Client.read(GetUser, &reply)
```

`result` is a `Result<User, Missing>`. Keep `reply` alive as long as any strings
borrow it. Later calls leave it intact. The two `try` expressions handle transport,
HTTP, validation, framing and unknown remote errors. The HTTP pool never replays
a failed request automatically. Set `client.authorization` for protected routes.

Use `Client.notify` to send a notification. For a JSON batch, call
`Client.Batch.new(a, limit)`, then `group.add(GetUser, &input, false)` for each
call. Save each returned ID. Passing `true` adds a notification with ID 0.
Use `Client.batch(&mut client, group)` and `Client.result(GetUser, &replies, id)`.
Replies are matched by ID even when reordered. An all-notification POST returns 204.

## Supply your own encoders and decoders

[packet.silk](packet.silk) uses a four-byte little-endian input, a 15-byte header
and schema-based MessagePack for success and failure. The handler stays the same.

```silk
import std.rpc as Rpc { Error }
import std.encoding.endian { readU32Le, writeU32Le }
import contract { GetUser, Lookup }

fn encodeLookup(value: &Lookup, dst: &mut [u8]) -> Result<usize, Error> {
  if (dst.len < 4) return .Err(.NoSpace)
  writeU32Le(dst, 0, value.id)
  return .Ok(4)
}

fn decodeLookup(src: &[u8]) -> Result<Lookup, Error> {
  if (src.len != 4) return .Err(.BadLength)
  return .Ok({ readU32Le(src, 0) })
}

const FastGet = Rpc.wire(GetUser, PacketV1)
  |> Rpc.payloadCodec(encodeLookup, decodeLookup)
```

Define `PacketV1` as an `Rpc.Protocol` with a media type, header parser and
frame writer. The parser maps the method number to a static name and reports
an offset and length covering the remaining bytes. The writer receives the
header and already encoded bytes. Version checks belong in your parser.

Use `Rpc.successCodec` and `Rpc.failureCodec` for a result and single declared
error. To override one direction or supply an exact capacity, use
`Rpc.payloadWith`, `Rpc.successWith` or `Rpc.failureWith` with an
`Rpc.Codec<T>` containing optional encode, decode and size functions. An omitted
direction uses MessagePack, so both peers must agree on that representation.
Tagged errors use their individual record schemas. Without a size function,
`.NoSpace` retries with a larger bounded slice. Encoders must tolerate retries.
Validation runs before encoding and after decoding. A failed write or excessive
byte count cannot publish a partial response.

Mount `Server.bind(FastGet, findUser)` with `Http.postWith("/rpc/v1", binary, PacketV1)`.
Use the same `FastGet` and that URL on the client. The binary socket at
`/rpc/ws/v1` takes one binary message per call. The route fixes the protocol.
There is no fallback to JSON.

## Slow handlers and streams

Plain handlers run on the HTTP loop. [slow.silk](slow.silk) shows how to run blocking
work with `std.rpc.jobs.Executor`. The example uses two workers, four waiting
jobs and a 500 ms deadline including queue time. The worker owns the request
and verified claims. Check `ctx.cancelled()` in long operations. A deadline
cannot interrupt an arbitrary blocking call. HTTP saturation returns 503 and an
expired job returns 504 when the worker checks the deadline.

| Route | Behavior |
| --- | --- |
| `/rpc/ws` | JSON-RPC over text messages. Use `Socket.call` with one outstanding nonzero ID. |
| `/jobs` and `/jobs/ws` | Worker dispatch. The socket accepts single calls with distinct nonempty string IDs up to 128 bytes. Up to 32 calls per socket may finish out of order. |
| `/streams/v1` | POST a stream request and read NDJSON. |
| `/streams/v1/ws` | Open, grant credit and cancel by stream ID. |
| `/streams/v1/packed` and `/streams/v1/packed/ws` | Same controls with binary item frames. |

```sh
curl -N http://127.0.0.1:3100/streams/v1 -H 'Content-Type: application/json' \
  -d '{"v":1,"method":"ticks","params":{"id":2}}'
```

[The source](ticks.silk) defines `procedure`, `start` and `next`. Each stream
sends items followed by one end or error event. [The stream client](stream_client.silk)
uses `Reader.open`, `Reader.next` and `stream.source.cancel()`. Item data can
borrow the reader until the next mutable operation.

On the socket, send these as separate text messages. One credit permits one
event, including the terminal event. Grant 1 to 8 at a time. A socket can hold
32 streams. Withholding credit stops one stream while others continue.

```json
{"v":1,"type":"open","id":"s","method":"ticks","params":{"id":2}}
{"v":1,"type":"credit","id":"s","count":1}
{"v":1,"type":"cancel","id":"s"}
```

The first event is `{"id":"s","event":{"v":1,"item":{"id":2}}}`.
In Silk, use `Socket.open`, `Socket.control` (0 cancels) and `Socket.event` for
text events. Packed streams use `Rpc.successWith` for the item codec. A little-endian
u32 counts the following tag and body. Tag 0 carries item bytes, 1 ends the stream,
and 2 carries a JSON error event. Binary socket messages prefix each frame with
a one-byte ID length and the ID. These stream formats are specific to Silk.

## Export and measure

```sh
build/rpc/openrpc > build/rpc/openrpc.json
build/rpc/bench
silk test --stdlib stdlib --root examples/rpc examples/rpc/tests.silk
```

[reference.silk](reference.silk) builds the same OpenRPC 1.3.2 document served at
`/openrpc.json`. Add each JSON method to the document. Streams and custom binary
protocols are excluded. The schema writer exports the common JSON Schema subset.
Keep application validation in place for runtime checks a schema cannot express.

[bench.silk](bench.silk) warms reusable buffers and measures 10,000 invocations of
`Client.requestInto` alone, then together with `wire.handleInto`. It counts bytes
on the wire, payload bytes appended from scratch buffers into envelopes, and
allocator calls. The copy count covers those appends only. The benchmark excludes
network I/O and decoding replies on the client.

## Call Silk from Effect

The common wire format is strict JSON-RPC 2.0 with named parameters. This
example uses Effect 4.2.3. The URL transform preserves the exact path because
the HTTP protocol client otherwise appends a slash. The declared error schema
describes the complete JSON-RPC error object.

```ts
import { Effect, Layer, Schema } from "effect"
import { FetchHttpClient, HttpClient, HttpClientRequest } from "effect/http"
import { Rpc, RpcClient, RpcGroup, RpcSerialization } from "effect/rpc"

const Users = RpcGroup.make(Rpc.make("users.get", {
  payload: { id: Schema.Number },
  success: Schema.Struct({ id: Schema.Number, name: Schema.String }),
  error: Schema.Struct({
    code: Schema.Number,
    message: Schema.String,
    data: Schema.Struct({ id: Schema.Number })
  })
}))

const url = "http://127.0.0.1:3100/rpc"
const protocol = RpcClient.layerProtocolHttp({
  url,
  transformClient: c => HttpClient.mapRequest(c, HttpClientRequest.setUrl(url))
}).pipe(Layer.provide([
  RpcSerialization.layerJsonRpc({ strict: true }),
  FetchHttpClient.layer
]))

await Effect.runPromise(Effect.gen(function* () {
  const users = yield* RpcClient.make(Users)
  console.log(yield* users["users.get"]({ id: 1 }))
  console.log(yield* Effect.flip(users["users.get"]({ id: 2 })))
}).pipe(Effect.scoped, Effect.provide(protocol)))
```

See the [RPC design notes](../../docs/rpc-plan.md) for the matching Effect
server mount, wire examples and protocol boundaries.
