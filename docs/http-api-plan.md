# A simpler HTTP API for Silk

**Proposal for the standard library, based on Silk `727f906e0` and Effect 4.2.3.** All new names and examples below are design targets. The existing [HTTP server](../stdlib/http/README.md#server) and [typed schemas](../stdlib/schema/README.md) remain supported.

Start with a small router that handles everyday HTTP, static files and WebSockets. Add optional schema helpers to that router. For applications that share a contract with clients, let a single endpoint declaration drive both sides, tests and OpenAPI. A project can use all three styles on one listener. Keep the current low-level APIs as the escape hatch for custom protocols and performance-sensitive code.

See [the follow-up plan](http-api-next.md) for inline route lists, typed representations, distinct response schemas and streaming over HTTP/2.

## Implementation notes

The [HTTP guide](../examples/http/README.md) and [runnable examples](../examples/http/) show the implemented names and ownership rules. The design sketches below preserve the original proposal.

- [The small server](../examples/http/main.silk) uses an inline route list and `Web.text(path, value)`. The [contract](../examples/http/contract.silk) stays independent of handlers. Bindings live in `std.http.api.server`. The library checks types at compile time and path, method and registration conflicts when building the app.
- For a shared prefix and bearer policy use `Api.inGroup`. Reuse error schemas and route guards explicitly. A principal holds a static name. Use `Api.alternatives` to share one wire type or `Api.errors` to map different schemas per status. The owning client response and its borrowed view are separate.
- The [OpenAPI builder](../stdlib/http/api/openapi.silk) accepts one typed endpoint at a time. Documentation assets are opt-in. Contracts cover JSON, URL-encoded forms, multipart inputs, text, bytes and typed streams. Incremental server uploads and resumable producers work over HTTP/1.1 and HTTP/2.

### Local comparison

Before the follow-up changes, on Linux x86-64, using the Direct backend with `-O2`, the hand-written example for the same small site used 163 lines across two files and produced a 367,992-byte executable. The initial [web example](../examples/http/main.silk) took 18 lines and produced 426,840 bytes. Both used the same current HTTP transport. A counting allocator measured zero application allocations for 1,000 in-process GET requests to `/health` in each implementation. This excludes startup, request serialization, transport buffers and the test harness.

A separate sample reused a single `u32` record schema and handler across distinct operation IDs and paths. One endpoint produced 436,048 bytes and 30 produced 503,088 bytes. With warm compiler caches and fresh source locations, the median of three builds after a warm-up ranged from 13 to 24 ms across the four samples. These are local observations. They do not establish cold build times or throughput.

## What writing a server should feel like

### Small applications

```silk
import std.http.web as Web

struct Greeting<'a> { pub name: str<'a> }
fn hello(ctx: &mut Web.Context) -> Web.Reply {
  var value: Greeting = { try ctx.param("name") }
  return ctx.json(&value)
}

fn main() -> i32 {
  return Web.run(3000, {
    Web.get("/health", Web.text("ok")),
    Web.get("/api/hello/:name", hello),
    Web.ws("/ws", Web.echo()),
    Web.files("/", "public"),
  })
}
```

The goal is a complete runnable example in under 20 lines, including imports. No allocator setup, manual header arrays, status phrases, event loop plumbing or four socket callbacks for an echo server. `Web.run` binds loopback, owns the allocator and stop handle, reports startup failures and returns a process exit code. Expose a separate fallible build and serve path for custom endpoints, allocators, TLS, shutdown and workers.

Prototype the callback form first. If Silk needs a uniform route value, use `Web.handler(hello)` to wrap the callback explicitly. Aim to ship the core as a library with the current compiler.

### Validate one request without declaring an API

```silk
import std.schema as S

struct NewUser<'a> { pub name: str<'a> }
const NewUserSchema = S.Struct<NewUser>({
  .name = S.String |> S.lengthBetween(2, 80) |> S.fromKey("displayName"),
})

fn create(ctx: &mut Web.Context) -> Web.Reply {
  var input = try ctx.bodyJson(NewUserSchema)
  return ctx.createdJson(NewUserSchema, &input)
}
```

`Web.Reply` is a fallible result. A failed `try` becomes a problem response at the router boundary. Offer the same behavior through `ctx.params(schema)`, `ctx.query(schema)` and `ctx.headers(schema)`. Validate only the parts requested. Keep the raw request, response and deferred reply available through an explicit raw handler.

### Declare an endpoint once

```silk
import std.http.api as Api
import std.schema as S

struct UserPath { pub id: u32 }
struct User { pub id: u32, pub active: bool }
struct Missing { pub id: u32 }

const PathSchema = S.Struct<UserPath>({ .id = S.Int |> S.atLeast(1) })
const UserSchema = S.Struct<User>({ .id = S.Int |> S.atLeast(1) })
const MissingSchema = S.Struct<Missing>({})

const GetUser = Api.get("getUser", "/users/:id")
  |> Api.params(PathSchema)
  |> Api.success(200, UserSchema)
  |> Api.failure(404, MissingSchema)

fn lookup(p: &UserPath) -> Result<User, Missing> {
  return findUser(p.id)
}
```

`findUser` represents application code. Keep the schema and endpoint constants in a shared module with public visibility when imported by other packages. The server implementation stays in the server package.

| Consumer | Proposed use | Guarantee |
| --- | --- | --- |
| Server | `Api.bind(GetUser, lookup)` | A mismatched handler fails to compile. Returning `.Err(Missing)` selects the declared 404. |
| Client | `client.call(GetUser, &path)` | Build the URL, encode the request and decode by status and content type. |
| Tests | `Test.client(app)` | The same client can call the same route in memory. |
| Documentation | `OpenApi.document(UsersApi)` | Produce a 3.1 operation with `/users/{id}`, an integer parameter and both response schemas. |

For a write operation, add request parts and group policies incrementally. Here `ProjectPath`, `CreateQuery`, `TraceHeaders` and `ConflictSchema` stand for application schemas.

```silk
const CreateUser = Api.post("createUser", "/projects/:projectId/users")
  |> Api.params(ProjectPath)
  |> Api.query(CreateQuery)
  |> Api.headers(TraceHeaders)
  |> Api.payload(NewUserSchema)
  |> Api.success(201, UserSchema)
  |> Api.failure(409, ConflictSchema)
  |> Api.require(BearerAuth)

const UsersApi = Api.group("users")
  |> Api.add(GetUser)
  |> Api.add(CreateUser)
```

The handler receives a decoded project ID, query options, selected headers and validated body. The authentication policy supplies the principal and contributes its own error responses to the client and documentation. The client can build the request without importing any handlers.

A standalone experiment on this checkout compiled a `const fn` pipeline for parameters, success and failure with `S.Schema<T>` and a generic `bind` taking `*fn(&P) -> Result<A, E>`. A wrong parameter type failed inference. This establishes the basic type relationship. Heterogeneous route storage, borrowed values and full HTTP dispatch still need prototypes.

## Design and scope

| Effect capability | Proposed Silk module | Reuse |
| --- | --- | --- |
| `HttpRouter`, response helpers and middleware | `std.http.web` over `std.http.router` | [Handler, Request and Response](../stdlib/http/serve_types.silk), [Server](../stdlib/http/serve.silk) |
| `HttpStaticServer`, upgrades | `std.http.files` and socket routes | [File parts](../stdlib/http/serve_file.silk), [SocketHandler](../stdlib/http/serve_ws.silk) |
| Router schema helpers | `std.http.codec` | [Schema rules](../stdlib/schema/mod.silk), [typed JSON](../stdlib/json/typed.silk), [percent encoding](../stdlib/uri/percent.silk) |
| `HttpApiEndpoint`, groups, builder and security | `std.http.api` and `std.http.api.security` | Typed constants, ordinary functions, explicit state, optional [effect services](../examples/effect_rows/main.silk) |
| `HttpApiClient`, `HttpApiTest` | `std.http.api.client` and `std.http.api.testing` | [Client pool](../stdlib/http/pool.silk), in-memory request dispatch |
| `OpenApi`, Swagger and Scalar | `std.http.api.openapi` | Schema reflection and an optional documentation route |

Keep imports directional. The router has no dependency on schemas, client networking or documentation. The contract module has no dependency on the server implementation. Server binding, clients and documentation consume the contract independently. Keep TLS, static files and heavier codecs opt-in. Verify what a minimal program actually compiles and links.

## Delivery order

### 1. Ship the small server

**1a. Router and responses.** Compile a list of route declarations once at startup. Start with a simple matcher and measure before optimizing. Adapt it to `Handler` and `SocketHandler`. Each worker owns its mutable handler state. Support prefixes and groups, method helpers, named segments and a final wildcard. Rank literal segments ahead of parameters, then wildcards. Reject ambiguous registrations such as `GET /users/:id` and `GET /users/:name`. Strip the query before matching. Split segments before percent decoding and decode exactly once.

Return 404 on no path, 405 with `Allow` on a method mismatch, and use GET for HEAD when no explicit HEAD exists. Provide text, HTML, JSON, bytes, empty, redirect and status/header helpers. Have one place commit the response. A raw handler that sent, deferred or upgraded has already taken responsibility for the reply. Reuse the server's HEAD suppression and framing.

**1b. Files and sockets.** Mount a directory at any prefix, with index, MIME lookup, cache control and an opt-in SPA fallback for HTML navigation. Match explicit routes first. Keep unknown API paths and failed upgrades out of SPA fallback. Start with bounded startup loading for small sites, skip dotfiles and symlinks, and resolve requests against the published file list. Reject invalid escapes, traversal and decoded path separators. Add file-backed delivery via `serve_file.part`, conditional GETs and byte ranges for large assets. Keep potentially blocking file opens off the event loop.

Route WebSocket upgrades through normal middleware, check origin policy and credentials before acceptance, then dispatch open, message and close callbacks by route ID. Support echo, a single message callback, and full lifecycle handlers. Preserve text and binary opcodes, message limits and queue limits. Make clear that `sendTo` reaches sockets on the same worker. Keep the current HTTP/1.1 upgrade constraint.

**Exit check.** Replace the earlier hand-written example with one short program. Serve `/`, CSS and JS, `/health`, a dynamic greeting and `/ws` on one port. Show that HEAD, a missing asset, an ordinary GET to `/ws`, and a text and binary echo behave as documented. Publish this example before the contract layer is finished.

### 2. Make schemas useful on any route

Build a small codec per location with a shared error type. Both client and server will use these codecs in opposite directions.

| Location | First supported behavior |
| --- | --- |
| Path | Match placeholders by wire name, require every segment, enforce numeric width before validation. |
| Query | Distinguish absent and empty. Support optional scalars, strict decimal integers, booleans and UTF-8 strings. Reject duplicate scalars. Add explicit repeated fields later. |
| Headers | Match names case-insensitively, project only declared fields and reject ambiguous singleton values. Never expose credentials in diagnostics. |
| JSON | Require the declared media type, apply size limits, parse once and validate the record. Encode checked success and error bodies before writing headers. |

Use `S.fieldWireName`, `S.findFieldRule` and `S.validate`. Preserve aliases, optional fields, filters, checks and first-error order. A transformed type needs a wire schema plus a bidirectional `S.Codec<Wire, Value, Plan>`. Decode the wire representation, then transform it. Reverse those steps on output. Never infer a domain transformation from an arbitrary function.

For strict JSON, start with `JsonDoc.parse` plus `std.json.typed.decodeWithSchema` and `encodeWithSchemaToBuf`. They already handle missing, duplicate and unknown fields, integer range checks and schema validation for supported records. The [direct JSON decoder](../stdlib/schema/json.silk) initializes defaults and skips unknown fields. Keep its existing behavior for other callers. Document the strict default and how it affects adding fields to versioned APIs. Initially support copyable records and the field shapes the chosen codec can round-trip.

Keep the JSON document and decoded text buffers alive through handler execution and response encoding. Design the request owner so reading another slot does not invalidate earlier borrows. Never retain a request view in a worker job, socket or client result. Provide explicit owned copies for deferred work.

Use `application/problem+json` with status, stable code, input location and wire field name when available. A missing field error from the current typed decoder lacks the field name. Add optional diagnostic context there if needed, without a second parse. Use 400 for malformed or invalid input, 413 for size, 415 for media type, declared statuses for domain errors and a sanitized 500 for an invalid server response. Preserve transport failures separately.

**Exit check.** A POST using `NewUserSchema` accepts `displayName`, handles escaped strings and rejects missing, duplicate or invalid fields before calling the handler. A query integer that exceeds its Silk type fails before narrowing. The response uses the same alias. Verify that a failed output check sends no partial success.

### 3. Bind typed contracts to the same router

Deliver `GetUser` end to end first. Add query, headers and JSON payload slots next. For multiple slots, accept a typed request record with named parts, for example `input.params.id` and `input.payload.name`. Keep the single-slot shortcut. Allow a handler with explicit application state. Provide an adapter for Silk effect functions with services supplied per worker or request once the plain handler works.

Keep endpoint identity, method, path, schemas, statuses, media types and annotations in immutable declarations. Combine them into named groups with prefix, shared errors, middleware and security requirements. Validate that every endpoint has one implementation when building the server. A client can import just the contract.

Bind each function while all type parameters are known. Produce a uniform route entry with a specialized dispatch function and owned or statically valid state. Prototype two unrelated endpoints and a borrowed string payload before settling the representation. If a heterogeneous constant collection is awkward, register each typed endpoint into a builder separately. Keep unchecked casts and string-based handler lookup out of application code.

Check incompatible types during compilation. Check path placeholders against schema wire names at compile time where constant evaluation permits it. Otherwise fail construction before opening the listener. Reject duplicate operation IDs, missing implementations, conflicting methods and paths, and indistinguishable response alternatives. Introduce multiple declared failures through tagged error variants with explicit status mappings.

Order the request work deliberately. Match the route, apply request metadata and auth, decode the selected slots, invoke the handler, encode the result and finalize logging. Middleware can short-circuit. Start with request IDs, redacted logging, CORS and bearer authentication. Let authentication supply a typed principal. Distinguish 401 and 403 and describe both in the contract. The existing server receives a complete body before calling the handler, so retain transport-level limits even when authorizing before JSON parsing.

**Exit check.** Bind a public GET and an authenticated POST in one group beside raw routes. A handler returning the wrong success type fails compilation. Invalid declarations fail before binding a port. A declared 404 survives encoding, and unauthorized calls never reach the application handler.

### 4. Derive the client and in-memory tests

Implement `client.url(endpoint, input)` and `client.call(endpoint, input)` using the same path template, wire names and codecs. Start with an endpoint argument so callers retain inference without generated method names. Support a base URL, configurable transport, request middleware and client credentials. Use a pool for synchronous calls outside the server loop.

Return an owning response handle when decoded values borrow text. Its view distinguishes a success from a declared domain failure. Separate transport, invalid input, unexpected status, media-type mismatch and malformed response errors. Offer a caller-owned destination for longer-lived data. Never expose slices into the next pooled request.

The in-memory transport should exercise URL building, body encoding, routing, middleware, decoding and error mapping. A direct call to the business function would skip those contracts. Keep one real socket example for behavior that depends on the transport.

**Exit check.** Use one caller against both transports. Round-trip a successful GET, a declared 404 and an authenticated POST. Change a field alias in just the contract and confirm that the request, server and response agree. Inspect at least one expected wire message independently so matching client and server bugs cannot mask each other.

### 5. Generate OpenAPI 3.1

Walk the same groups and endpoint metadata. Emit operation IDs, path/query/header parameters, request bodies, success and error responses, security schemes and reusable components with stable names. Start with a deterministic offline JSON export. Then add opt-in `/openapi.json` and documentation UI routes. Keep UI assets out of the default server.

Build a small reusable exporter for the wire schema using `Type.fields<T>()` and public schema accessors. [`std.json.schema`](../stdlib/json/README.md#stdjsonschema) validates JSON Schema documents and instances. Exporting Silk types is new work. Capture the following distinctions.

- Serialize aliases and integer bounds, including the range of the Silk integer type. Reflect strict object decoding. Distinguish an absent optional property from an explicit JSON null and a missing query parameter.
- Silk string bounds count UTF-8 bytes. JSON Schema string lengths count Unicode code points. Describe byte limits with an extension and a note. Never publish them as equivalent `minLength` or `maxLength` constraints.
- Export the wire side of transformations. Treat arbitrary predicates and cross-field checks as runtime constraints. Allow descriptions and explicit schema overrides. Report unsupported shapes with the operation and field path.
- Document the HTTP upgrade handshake separately from its WebSocket message protocol. OpenAPI alone cannot express a full duplex conversation.

**Exit check.** Export the sample group twice with identical output. Check representative wire values against the generated component schemas and inspect required fields, aliases, authentication and 404 responses. Importing the client should not pull in documentation assets.

### 6. Extend only where transport support exists

| Follow-up | First useful increment | Dependency |
| --- | --- | --- |
| Typed WebSockets | `Web.wsJson(path, inbound, outbound, handler)` validates each message and encodes replies. Keep raw binary routes. | Reuse the codec and socket adapters. Define message failure, close and lifetime rules explicitly. |
| More representations | Status-specific headers, no-content results, text, bytes, form bodies and bounded multipart. | Select request decoding by Content-Type and response decoding by status plus media type. |
| Streaming | Incremental bytes, NDJSON and server-sent events, followed by streamed uploads. | Specify cancellation, flow control and errors after headers first. Current `Request` buffers the body and `Deferred` completes one reply. True streaming needs transport work. |
| Larger deployments | Bounded background work, multiple workers, TLS and per-worker services. | Reuse `Deferred`, `runSocketWorkers`, `Stop` and the existing TLS adapter. Document which state can cross threads. |

## Implementation sequence and review

1. **First change:** make the tiny router compile with a constant reply, a function, a path parameter, and a plain 404. Settle how replies borrow data and how the raw adapter commits a response. Record source lines, build time, binary size and allocations per request against the current hand-written equivalent.
2. **Second change:** ship static and socket routes with the small public example. Keep file cache limits and reload behavior visible in its README.
3. **Next changes:** deliver the schema helpers, then one typed endpoint and its binding. Reuse this endpoint for the client and OpenAPI work, which can proceed independently once the metadata is stable.
4. **Before expanding the API:** compare the hand-written and proposed applications again. Inspect diagnostics for a bad handler and bad wire data. Check how build time and binary size scale with many endpoints sharing the same schemas. Keep shared matching and HTTP machinery outside the generic dispatch functions.

Use existing Silk test fixtures where possible. Add focused checks for new behavior at the lowest layer that observes it. Reuse [server tests](../stdlib/http/serve_tests.silk) for real transport setup and the [schema example](../examples/json_schema/) for alias and refinement patterns. Avoid duplicating protocol or schema tests in every consumer. No new CI job is needed for this proposal.

## References

The comparison uses the published Effect 4.2.3 sources for [HTTP](https://unpkg.com/browse/effect@4.2.3/src/http/) and [HTTP API](https://unpkg.com/browse/effect@4.2.3/src/http-api/). The proposed Silk surface follows the same division between ordinary routes and reusable contracts. Its syntax and ownership model follow Silk's existing [schema pipelines](../stdlib/schema/README.md#transformations) and [server lifecycle](../stdlib/http/README.md#server).
