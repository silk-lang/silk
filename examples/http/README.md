# HTTP servers and shared contracts

From the repository root, [build Silk](../../README.md#building-silk) and use this checkout's standard library.

```sh
source build/activate
silk --stdlib "$PWD/stdlib" examples/http/main.silk -o build/http-main
(cd examples/http && ../../build/http-main)
```

Open [the echo page](http://127.0.0.1:3000/) or request [/health](http://127.0.0.1:3000/health) and [/api/hello/Ada](http://127.0.0.1:3000/api/hello/Ada). The working directory matters because the site lives in `public/`. Stop the foreground example with Ctrl+C.

## Routes

The complete [small server](main.silk) uses an inline list of routes. You can also name the list with `const routes: &[Web.Route] = { ... }`, as in [api.silk](api.silk). Runtime lists borrow a temporary array and cannot escape its scope. With an older compiler, write `Web.run(3000, [_]Web.Route { ... })` instead.

```silk
import std.http.web as Web

struct Greeting<'a> { pub name: str<'a> }

fn hello(ctx: &mut Web.Context) -> Web.Reply {
  var value: Greeting = { try ctx.param("name") }
  return ctx.json(&value)
}

fn main() -> i32 {
  return Web.run(3000, {
    Web.text("/health", "ok"),
    Web.get("/api/hello/:name", hello),
    Web.ws("/ws", Web.echo()),
    Web.files("/", "public"),
  })
}
```

- [Web](../../stdlib/http/web.silk) borrows the routes and their state. Keep bindings alive while serving. `Web.run` builds an app and listens on loopback. For custom settings use `Web.App.build`, change `app.policy`, and call `Web.serve` with an endpoint, [options and a stop handle](../../stdlib/http/README.md#server).
- Choose `get`, `post`, `put`, `patch`, `delete`, `head` or `route`. Use `Web.prefix(route, "/v1")` to mount an ordinary route. A literal wins over `:name`, which wins over a final `*tail`. Matching ignores the query string. Each path is decoded once. Traversal, escaped separators and malformed escapes return 400. Ambiguous routes fail at startup. A known path with the wrong method returns 405 with `Allow`. HEAD falls back to GET with the body suppressed.
- [Context](../../stdlib/http/context.silk) provides `text`, `html`, `json`, `bytes`, `empty`, `redirect`, `header` and `send(status, mediaType, bytes)`. Send one reply. A handler can also use `ctx.request` and `ctx.response` directly, including `defer()`. A successful return with no reply produces 500.
- Use `Web.filesWith` and [file options](../../stdlib/http/files.silk) for a different index, cache policy or SPA fallback. An explicit route takes precedence. The longest matching file mount wins. The fallback requires an HTML request without a filename extension and skips upgrades and the reserved API and socket paths.

### Publishing files

Publish from a trusted, stable directory. Startup skips hidden entries and symlinks under the root, indexes at most 4,096 files per worker, and keeps up to 8 MiB of data in memory. Files over 256 KiB or beyond that budget use up to 128 preopened handles. The server supports weak ETags, conditional GET and single byte ranges. It never opens a request path. Replace files atomically and rebuild the app to publish changes. Editing open files in place can invalidate the indexed lengths and tags.

### WebSockets

`Web.ws` takes one callback for complete messages. `Web.sockets` also accepts open and close callbacks. Echo preserves binary and text opcodes. An ordinary GET to the socket route returns 400. Upgrades use HTTP/1.1. The default policy accepts a missing Origin or an HTTP(S) origin whose authority matches Host. Set `app.policy.origin` to a specific allowed browser origin, especially behind a proxy. Apply credentials separately with `Web.protected` or a route guard. See the low-level [socket limits and lifecycle](../../stdlib/http/README.md#server). `sendTo` only reaches sockets on that worker.

[The API server](api.silk) uses `Server.wsJson` to validate text messages and encode replies. Send `{"displayName":"Jane"}` to `ws://127.0.0.1:3001/ws` to receive `{"displayName":"accepted"}`. Binary input closes with 1003, malformed JSON with 1007, invalid input with 1008 and invalid output with 1011. The HTTP handshake appears in OpenAPI. The message protocol is documented separately here.

## Validate one route

[forms.silk](forms.silk) listens on port 3003. Its JSON and form handlers both read `displayName` into `name` and write the wire alias back. A value can borrow decoded text. Keep the document or form alive separately when using that value while mutating the response.

```silk
fn submit(ctx: &mut Web.Context) -> Web.Reply {
  var doc = try ctx.jsonDocument()
  var input = try codec.json(NewUserSchema, &doc)
  return ctx.createdJson(NewUserSchema, &input)
}
```

Use `ctx.bodyJson(schema)`, `ctx.form(schema)`, `ctx.params(schema)`, `ctx.query(schema)` and `ctx.headers(schema)` to decode selected request parts. For a domain conversion, pass the wire schema and a [bidirectional codec](../../stdlib/schema/README.md#transformations) to `ctx.decode` and `ctx.encode`. HTTP fields support strings, booleans and decimal integers up to 64 bits. Optional fields distinguish absence from an empty string. Duplicate scalar values and integer overflow fail. Header matching ignores case. JSON objects reject undeclared fields. Checked responses validate before committing headers.

Use `multipart.parse(ctx.request, maxParts, maxPartBytes)` for bounded, buffered uploads. Iterate `try parts.next()`. Parts borrow request memory. Treat a supplied filename as untrusted metadata.

## Share an API between server and client

Run these from the repository root. Keep the server running while using the client in a second shell.

```sh
silk --stdlib "$PWD/stdlib" examples/http/api.silk -o build/http-api
silk --stdlib "$PWD/stdlib" examples/http/client.silk -o build/http-client
silk --stdlib "$PWD/stdlib" examples/http/openapi.silk -o build/http-openapi
build/http-api
```

```sh
build/http-client
curl -i http://127.0.0.1:3001/users/1
curl -i http://127.0.0.1:3001/users/4
curl -i 'http://127.0.0.1:3001/users?limit=2' \
  -H 'Authorization: Bearer demo' -H 'X-Trace: sample' \
  -H 'Content-Type: application/json' -d '{"displayName":"Jane"}'
build/http-openapi > build/users.json
```

The client prints Ada and Jane. The HTTP calls return 200, 404 and 201. The example uses a fixed demo token and a sample directory with no persistence. Use a real verifier in a deployed application.

The [contract](contract.silk) imports only schemas and [endpoint declarations](../../stdlib/http/api/mod.silk). Declare a public operation once.

```silk
const Users: Api.Group = { "users", "/users", false }
pub const GetUser = Api.get("getUser", "/:id")
  |> Api.params(PathSchema)
  |> Api.success(200, UserSchema)
  |> Api.failure(404, MissingSchema)
  |> Api.inGroup(Users)
```

- **Server** — [Bind](../../stdlib/http/api/server.silk) the path-only endpoint with `const get = Server.bind(GetUser, lookup)`, then include `get.route()` in your list. Use `bindBody` for only a body, `bindAll` for `Input` and `Principal`, or `bindWith` for a service with a `handle` method. Use `Server.runEffect` after supplying effect services with `with`. Run `Server.check(Operations[..], routes[..])` to verify coverage of a declared set before starting.
- **Inputs and outputs** — Add `Api.query`, `Api.headers`, `Api.payload` for JSON or `Api.form` for a URL-encoded record. Omitted success defaults to 204 and `Api.Empty`. Use `Api.alternatives` with a selector for additional statuses sharing an error record. `Api.responseHeaders` declares fixed headers by status. For distinct error payloads use `Api.errors`, as shown below.
- **Policies** — A group carries a prefix, tag and bearer requirement. Reuse error schemas with `Api.failure` and attach guards with `Web.before`. For matched routes, the global before hook runs before authentication, followed by the route guard and decoding. A guard can reply or return a problem. A bearer verifier maps a token to an optional static principal name. Failure returns 401. Return `codec.forbidden` from a guard for 403. The server normally buffers the body before dispatch. Set transport limits even on authenticated routes.
- **Observability** — Enable `app.policy.requestIds` for per-worker IDs. The `after` callback gets the ID, method, route template and status, with zero for deferred work. It receives no query, credential or body. Configure `cors` and `allowHeaders` for cross-origin requests. Browser origin checks on WebSockets are separate.
- **Client** — Use [Client.new](../../stdlib/http/api/client.silk) with an allocator, base URL and pool. `Client.url` builds the URL separately. Set `token` for bearer operations or `before` for custom fields. Synchronous calls belong outside the server loop. `client.call(GetUser, &path)` or `callAll` returns an owning reply. `Client.read(GetUser, &reply)` returns an outer decoding result and an inner success or declared error. Keep the reply alive while borrowing text. Copy values that must outlive it. Invalid input, network failures, problem responses, unexpected statuses, wrong media types and invalid output have separate error cases.
- **Tests** — Substitute [Local](../../stdlib/http/api/testing.silk) with an empty base URL to exercise HTTP serialization, routing, policy, decoding and replies in process. Use a real connection for upgrades, deferred replies and streaming.

```sh
silk test --stdlib "$PWD/stdlib" --root "$PWD/examples/http" examples/http/api.silk
```

### Status codes, representations and headers

[Create](contract.silk) maps each error variant to a status. Each payload record provides a `schema()` method. The compiler checks the table for missing cases and duplicate statuses. The server writes just the selected record. For example, the request for Ada gets 409 with `{"id":1}`, while admin gets 422 with `{"field":"displayName"}`. The client reconstructs the variant using the status and validates the payload against that schema.

```silk
pub enum CreateError<'a> { Conflict(Conflict), Invalid(Invalid<'a>) }

pub const Create = Api.post("create", "/users")
  |> Api.query(QuerySchema)
  |> Api.headers(HeaderSchema)
  |> Api.payload(NewUserSchema)
  |> Api.success(201, UserSchema)
  |> Api.errors(Api.cases<CreateError>({ .Invalid = 422, .Conflict = 409 }))
  |> Api.responseHeaders({ { 201, "Cache-Control", "no-store" } })
  |> Api.bearer()
  |> Api.group("users")
```

The `SendFile` and `Note` fixtures in [api.silk](api.silk) show the other buffered formats. Run them with the test command above. They use [std.http.api.media](../../stdlib/http/api/media.silk).

- Use `Api.body(PacketSchema, media.plain(1024))` for UTF-8 and `media.binary(1024)` for opaque bytes. Both use a record with one `str` field. Set a custom media type with an `Api.Format` value. Sizes are in bytes.
- Use `Api.multipart({ { "file", "application/octet-stream", true, false, 1024 } }, 1, 4096)` for a required singleton. Each rule gives the wire name, content type, required flag, repetition flag and byte limit. The final arguments cap part count and total body bytes including framing. Supply an `Api.Upload` containing the parts to `callAll`. A handler can use `input.payload.get("file")` or iterate `input.payload.parts`. The parser treats filenames as metadata.
- Use `Api.produces({ { 201, media.binary(1024) }, { 201, media.plain(1024) } })` for alternate responses. Set `client.accept` to choose. An absent Accept selects the first representation. Quality weights and wildcards are supported. The server varies on Accept and returns 406 when none match.
- Use `Api.outputHeaders({ { 201, "Location", .String, true } })` to require a value supplied by `ctx.header` in a guard or a `Server.bindContext` handler. The other scalar kinds are `.Integer` and `.Boolean`. Set the last flag to false for an optional header. Each name may occur once per status. Use `reply.header("Location")` or `reply.headers(schema)` to read selected fields, including aliases declared with `S.fromKey`. Like `reply.bytes()`, these views borrow the response. Use `reply.copyBody(allocator)` for a separate owning buffer.

### OpenAPI and JSON Schema

Open [the self-contained reference](http://127.0.0.1:3001/docs) or [the JSON document](http://127.0.0.1:3001/openapi.json). [reference.silk](reference.silk) builds the same OpenAPI 3.1 document offline. Add endpoints in a stable order with `Document.add` and handshakes with `addSocket`. Use `addStream` for feeds. It documents the wire media type, byte limits and the record schema in `x-itemSchema`. Timing and cancellation are application behavior. Use `addWith` for explicit request, success or failure schema objects. Overrides affect documentation only. Check `document.operation` and `document.field` when export fails.

The [standalone exporter](../../stdlib/schema/json_schema.silk) uses wire names, required properties, integer bounds and nullability. JSON Schema counts string length in Unicode code points. Silk counts bytes, so descriptions spell out runtime bounds. OpenAPI adds `x-minBytes`, `x-maxBytes` and `x-runtimeChecks` where applicable. Application predicates still run in Silk.

## Transport examples

Compile any entry below as for `main.silk`, changing the entry file and output name.

| Entry | Address | Behavior |
| --- | --- | --- |
| [forms.silk](forms.silk) | 127.0.0.1:3003 | POST to `/json`, `/form` or `/multipart` |
| [streams.silk](streams.silk) | 127.0.0.1:3002 | GET `/events` or `/numbers`, POST bytes to `/count` |
| [workers.silk](workers.silk) | 127.0.0.1:3004 | Two loops with an app per worker and four concurrent background jobs for POST `/echo` |
| [tls.silk](tls.silk) | localhost:8443 | Link with `-lssl -lcrypto` and supply `chain.pem` and `key.pem` in the working directory for HTTPS and WSS |

### Streaming requests and responses

Run [streams.silk](streams.silk) and [the reader](stream_client.silk) in separate shells.

```sh
silk --stdlib "$PWD/stdlib" examples/http/streams.silk -o build/http-streams
silk --stdlib "$PWD/stdlib" examples/http/stream_client.silk -o build/http-reader
build/http-streams
```

```sh
build/http-reader
curl -N http://127.0.0.1:3002/ticks
printf '{"number":1}\n{"number":2}\n' | curl -i --data-binary @- \
  -H 'Content-Type: application/x-ndjson' -H 'Authorization: Bearer demo' \
  http://127.0.0.1:3002/ticks
curl -F file=@examples/http/main.silk http://127.0.0.1:3002/parts
```

[feeds.silk](feeds.silk) shares the media type, item schema and byte limits between the server and client.

```silk
pub struct Tick { pub number: u64 }
const TickSchema = S.Struct<Tick>({ .number = S.Int |> S.atLeast(1) })
pub const Ticks = Api.get("ticks", "/ticks") |> Api.events(TickSchema, 128, 4096)
pub const Ingest = Api.post("ingest", "/ticks") |> Api.bearer() |> Api.ndjson(TickSchema, 128, 4096)
pub const Download = Api.get("download", "/bytes") |> Api.bytes(4194304)
```

- **Send** — Bind the feed with [Streaming.route](../../stdlib/http/api/streaming.silk). Use `ctx.stream(Streaming.producer(feed, ctx.alloc, pull))` for ready data or `Streaming.asynchronous` for a poll callback. Encode records with `Streaming.write(feed, &item, out)`. Each NDJSON line or SSE data line carries one JSON record. The example supports single-line data events. HTTP/1.1 uses chunks and HTTP/2 uses DATA frames under flow control.
- **Wait** — Poll returns `.Piece`, `.Pending` or `.End`. Before returning pending, call `wait.park()` once and move its `Wake` to the event source. Call `wake()` once to resume. Dropping an unused permit aborts production. Callbacks run on the serving worker and must return promptly. Headers commit before the first pull. A later error closes the HTTP/1.1 connection or resets the affected HTTP/2 stream. The optional `state.finish` callback runs once and reports whether production completed. Delivery to the peer is independent.
- **Receive** — Set `Options.consume` to a header-only selector. For an authenticated feed call `Streaming.admit` with the same verifier as `app.policy.authenticate`. It checks the bearer token before calling the sink. Dispatch reuses the principal. `Streaming.consume` validates complete records across arbitrary splits. The final handler sees `request.upload()` and an empty buffered body. Stage side effects until the entire request and any route guards succeed. Use `multipart.stream` for part callbacks with first and last flags, as in `/parts`. The older `Options.upload` selector runs before application authentication on HTTP/1 only.
- **Read** — [reader.open](../../stdlib/http/api/reader.silk) takes a plain or TLS HTTP/1.1 pool, base URL, GET feed and request headers. Call `reader.next(&mut events, Ticks)` or `bytes.nextBytes()` until `.None`. A borrowed record or byte slice lasts until the next mutable operation. Copy lasting data with `ByteBuf.fromSlice`. A malformed later record fails that read. Cancelling or dropping the reader closes its connection and leaves the pool available for new calls.

For blocking work, [Limit.submit](../../stdlib/http/background.silk) copies the payload before deferring the response and starts a thread per accepted job. Saturation returns 503. Use the underlying `Deferred` handle with your own executor for a persistent pool. Check `gone()` before expensive work.
