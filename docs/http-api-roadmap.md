# HTTP API roadmap and verification

All eight steps have implementations in this checkout. The [HTTP guide](../examples/http/README.md) covers the public API and the [HTTP/2 guide](../stdlib/http/HTTP2.md) describes transport limits. The sections below retain the design goals and acceptance checks.

| Step | Implementation | Runnable example or fixture |
| --- | --- | --- |
| 1. Typed streams | [Bindings](../stdlib/http/api/streaming.silk) and [HTTP/1.1 readers](../stdlib/http/api/reader.silk) | [Project contracts](../examples/http/feeds.silk) and [client](../examples/http/stream_client.silk) |
| 2. Multiplexing and uploads | [HTTP/2 owner](../stdlib/http/api/h2.silk), [verified TLS](../stdlib/http/api/h2_tls.silk) and [upload writer](../stdlib/http/api/upload.silk) | [Concurrent transfers](../examples/http/multiplex.silk) |
| 3. Pausable sinks | [Upload.offer and resume](../stdlib/http/stream.silk) | [Multipart pause](../examples/http/streams.silk) and [server loop tests](../stdlib/http/serve_tests.silk) |
| 4. SSE | [Decoder and reconnect clock](../stdlib/http/sse.silk) | [Split event fixture](../examples/http/stream_client.silk) and [live reconnect](../examples/http/multiplex.silk) |
| 5. Success cases | [Status tables](../stdlib/http/api/mod.silk) and [OpenAPI export](../stdlib/http/api/openapi.silk) | [Jobs](../examples/http/api.silk) |
| 6. Repeated fields | [Ordered values](../stdlib/http/fields.silk) and [decoding](../stdlib/http/codec.silk) | [Search and response cookies](../examples/http/api.silk) |
| 7. Typed principals | [Request-owned claims](../stdlib/http/security.silk) and [policy](../stdlib/http/web.silk) | [Upload admission](../examples/http/streams.silk) |
| 8. WebSockets | [Typed messages](../stdlib/http/api/socket.silk), [HTTP/2 adapter](../stdlib/http/api/socket_h2.silk) and [server tunnels](../stdlib/http/serve_tunnel.silk) | [WS and HTTP/2](../examples/http/socket_client.silk) and [WSS and TLS](../examples/http/secure_client.silk) |

## Local verification

On Linux x86-64 the existing health-route comparison still observed zero application allocator calls for 1,000 in-process requests. An independent Node TLS peer received 262,144 upload bytes with 32 newlines over each of HTTP/1.1 and HTTP/2. With an 8 KiB receive window, one stalled download, one short GET and an upload, the Silk HTTP/2 client recorded 8,194 bytes of queued payload. This measures retained DATA, excluding allocator capacity and transport buffers. The same client handled a malformed later event and refused a new request after peer GOAWAY.

A separate Node HTTP/2 client exercised cancellation during a multipart pause, a late wake, a fragmented text message with an intervening Ping, an origin rejection and an ordinary GET during a WebSocket reset. The Silk fixtures cover wake-before-park, the exact multipart file payload, typed failures, ID reset and cross-protocol socket delivery. The independent wire checks were local experiments. The repository tests remain in Silk.

## 1. Compose a stream with an endpoint

The original Feed shortcut represented a bare endpoint. Channel now retains the complete operation and item schema.

- Let an operation declare one streaming direction, media type, item schema and limits. Preserve the existing feed builders as shortcuts. Share path matching, parameter decoding, URL building, authentication and response selection with buffered operations.
- Bind a typed producer or sink to the operation. Have the binding apply the record codec and limits automatically. Decode path, query and header fields once. Copy any state that outlives the request borrow. Run admission and authorization once before consuming protected uploads.
- Return a declared error or an owning reader when opening the response. After headers commit, report failures through the reader and terminate the transfer. Document the distinction in OpenAPI and the guide.

**Check** a protected `GET /projects/:id/ticks?after=7` with a required aliased header. Verify the encoded URL, a typed 404, the first valid event and a malformed later record. Exercise the same path on an upload and count verifier calls.

## 2. Add an HTTP/2 client transport and incremental uploads

Build on the [existing HTTP/2 session](../stdlib/http/HTTP2.md). Keep the [HTTP/1.1 pool](../stdlib/http/pool.silk) available. Keep framing decisions out of schema codecs.

1. Use a single owner per session to dispatch events by stream ID. Key connections by origin and TLS policy. Respect ALPN, peer limits and GOAWAY. Bound per-stream queues, total queued bytes and time spent serving one stream. Replenish receive credit as callers consume data.
2. Give the reader a transport adapter. Preserve the rule that a borrowed piece expires on the next mutable operation. Cancelling an HTTP/2 reader resets that stream. An incomplete HTTP/1.1 response still closes its connection.
3. Add request writers for bytes, records and multipart files. Pull only with available capacity. Handle partial writes, early rejection, finish and cancellation. Never replay a partially sent upload automatically.

**Check** two readers and an upload on one TLS connection. Stall one reader at an 8 KiB window, finish the other, cancel the stalled stream and complete another request. Verify a large upload against an independent wire fixture over both HTTP versions. Record peak queued bytes and exercise GOAWAY.

## 3. Allow an upload sink to pause

Extend [Upload](../stdlib/http/stream.silk) with a callback that reports consumed bytes and readiness. Adapt synchronous consumers as consuming the entire piece. Keep at most a bounded unread suffix and one outstanding wake permit per sink.

- Suspend HTTP/1 reads while paused. On HTTP/2 withhold stream credit while continuing to process unrelated streams and connection control frames. Account for bytes already in flight.
- Distinguish a sink deadline from a slow sender. Handle wake-before-park, stale wakes, reset, disconnect and shutdown. Run cleanup once. Complete a trailing or empty body only after the sink accepts the last piece.

**Check** a sink that pauses halfway through a multipart boundary, resumes and receives every file byte once. Reset it while paused and verify a late wake leaves another request unaffected.

## 4. Support full server-sent events

Extend the [record parser](../stdlib/http/api/records.silk) with a bounded SSE line parser and an event envelope. Join multiple data lines before schema decoding. Support event names, IDs, retry intervals, comments, CR, LF and CRLF, including split delimiters. Keep the current single-record helper.

Make reconnect optional. Send the last event ID on a fresh request, honor valid retry hints within configured bounds and stop on cancellation or HTTP 204. Surface authentication and schema failures to the caller. Document possible redelivery.

**Check** a byte-split event fixture, an ID reset, a reconnect with the expected header, and cancellation during the retry delay.

## 5. Map multiple success statuses to typed results

Generalize the [error case table](../stdlib/http/api/mod.silk) to success variants. Keep the single-success builder. Select a variant by status, then a representation by media type. Validate mappings before serving, including empty 204 and 205 cases. Use the same table for the server, client, local transport and [OpenAPI](../stdlib/http/api/openapi.silk).

**Check** one operation returning 200 with a record, 202 with a job receipt or 204 without a body. Reject duplicate statuses and a response containing another case's payload. Check component references against the actual wire data.

## 6. Support repeated fields explicitly

Add an opt-in collection rule to [field codecs](../stdlib/http/codec.silk). Preserve scalar duplicate rejection. Keep order and distinguish absence from an empty value. Bound counts and total bytes. Give decoded collections an owner that lives as long as their views.

Encode repeated query keys individually. Preserve separate header lines when required, especially for `Set-Cookie`. Only split lists when the field's grammar permits it. Keep authentication and transport framing fields under their existing controls. Describe serialization in OpenAPI.

**Check** repeated Unicode query values, multiple response cookies and duplicate singleton rejection using independent requests and responses.

## 7. Carry typed identities across admission and dispatch

Keep the static bearer-name adapter. Add a verifier that can return a typed principal with request-owned data and a typed policy failure. Start with bearer and header API keys. Let groups state which schemes they accept and let the client supply credentials per origin.

Share the verified identity with buffered handlers, upload sinks and socket handshakes. Define what must be copied for background work. Describe schemes, challenges, 401 and 403 in OpenAPI. Keep credentials out of errors and logs.

**Check** missing credentials, insufficient scope and a valid principal. A denied upload must deliver zero bytes to the sink. A permitted one must run the verifier exactly once.

## 8. Extend WebSocket clients and transports

First wrap the [existing WebSocket client](../stdlib/http/websocket_client.silk) with the same inbound and outbound schemas used by the server. Preserve raw binary access, fragmentation, control frames, limits and close codes.

Then implement [RFC 8441](https://www.rfc-editor.org/rfc/rfc8441) as a separate change. Negotiate extended CONNECT before opening a WebSocket stream. Validate its pseudo-headers, use a successful 2xx handshake and carry frames in DATA under flow control. Preserve HTTP/1.1 Upgrade support and apply the same origin and authentication policy on both paths.

**Check** a typed exchange over WS and WSS, invalid messages and clean closure. On HTTP/2, verify behavior with and without the peer setting. Reset a socket while a normal request on the same connection completes.

## Review criteria

Use [the local transport](../stdlib/http/api/testing.silk) for finite wire contracts and fragmented in-memory inputs for record parsers. Reuse [server](../stdlib/http/serve_tests.silk) and [TLS](../stdlib/http/serve_tls_tests.silk) fixtures for scheduling and flow control. Keep protocol interoperability checks independent of the matching Silk encoder. Compare ordinary route allocations and peak buffering with the [previous measurements](http-api-next.md#local-checks) before enabling new defaults.
