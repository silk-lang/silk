# HTTP/2 and HPACK

Use [std.http.http2](http2.silk) for HTTP/2 client and server streams. The convenience function `get` handles one GET on a fresh connection. Use `Session` for concurrent streams, uploads, trailers or responses. The caller supplies a transport implementing `Reader` and `Writer`. The module performs no DNS, dialing or TLS setup. HTTP/1.x clients remain separate. To answer HTTP/2 requests, use the [server](README.md#server), which handles this protocol by itself.

## TLS

For HTTPS, verify the host and require ALPN `h2` before sending the connection preface. This example uses the [optional TLS provider](../tls/) and requires the libcrypto of OpenSSL 3 with `-lcrypto`.

```silk
import std.http
import std.http.http2
import std.mem.allocator { AllocRef }
import std.tls { Client }

fn fetch(a: AllocRef) -> Result<http2.Response, http2.Http2Error> {
  var socket = match http.dial("example.org", 443, 5000) {
    .Ok(s) => s, .Err(_) => { return .Err(.IoFailed) },
  }
  socket.setReadTimeoutMs(5000)
  socket.setWriteTimeoutMs(5000)
  var protocols: [1]str = { "h2" }
  var stream = match Client.connectWithAlpn(socket, "example.org", protocols[..]) {
    .Ok(s) => s, .Err(_) => { return .Err(.IoFailed) },
  }
  var result = http2.get<Client>(a, &mut stream, "https", "example.org", "/", 1048576)
  _ = stream.shutdown()
  return result
}
```

On plaintext TCP, use `http2.get<TcpStream>(a, &mut socket, "http", authority, target, maxBody)` only with a peer known to speak HTTP/2 immediately. Do not use HTTP/1.1 upgrade. For either transport, include the non-default port in the authority, start the target with `/`, and keep the authority consistent with the connected origin. The scheme argument controls the request pseudo-header only. The socket timeouts apply per operation. Apply an overall deadline separately.

## Typed readers and uploads

[The multiplexed client](api/h2.silk) owns a single session per origin and TLS policy. Use [h2_tls.connect](api/h2_tls.silk) with `ClientOptions` to verify the host and require `h2` ALPN. A plaintext `Mux.new` needs a peer known to speak HTTP/2 immediately. The [runnable example](../../examples/http/multiplex.silk) sends two GETs and a POST before it waits for any of them.

`Mux.pump(false)` dispatches at most one event without waiting on TCP and TLS. `status`, `read` and `write` pump other streams while waiting. Use `writable` before pulling a file slice. `close(id)` cancels or releases only that handle. `draining()` prevents new opens after GOAWAY. The caller decides whether to create a new connection. Request bodies are never replayed automatically.

The session limits stream count and per-stream credit. The multiplexer also limits queued DATA to `maxQueued` (16 MiB by default). `peakQueued()` counts retained DATA bytes, including the last borrowed piece until released. It excludes buffer capacity, header storage, decoded records and TLS. With low-level sessions, call `manualCredit(id)` before receiving DATA and `consumed(id)` after consuming all delivered bytes. Connection credit continues while one stream waits.

## Extended CONNECT

Set `Options.extendedConnect` on a socket server, or use `newWithConnect(..., true)` on a low-level server session. This advertises `SETTINGS_ENABLE_CONNECT_PROTOCOL` in the initial settings. The default is off. A client must observe `peerConnect()` before opening a tunnel. Use `:method = CONNECT`, `:protocol = websocket`, `:scheme`, `:authority`, `:path` and `sec-websocket-version = 13`. Keep the request stream open. Omit Connection, Upgrade, Sec-WebSocket-Key and Sec-WebSocket-Accept. A successful handshake uses status 200. Masked client frames and unmasked replies travel in DATA. The high-level [socket adapter](api/socket_h2.silk) handles framing, Ping and Close. This path uses the base protocol without extensions or subprotocol selection.

## Persistent connections

Use one `Session` per transport. Set socket timeouts and establish TLS with ALPN `h2` first, then pass the transport to `Session.new`. The session owns the transport, buffers input and output and runs both roles. It does no background I/O. Drive it in one task and retain it between messages.

- Calls that send only queue frames. The queue goes out in one write when you call `flush()`, when `receive` has no complete frame left and must read, or before a call adds to a queue that has reached 64 KiB. A loop that ends in `receive` needs no explicit flush. Call `flush()` before doing anything else that takes time or waits.
- Over `TcpStream` and the streams of `std.tls`, only `receive`, `flush` and `shutdown` wait. The other calls queue what the peer does not take yet. While output is blocked, `sendData` accepts nothing and `writable(id)` is zero for every stream, as without send credit. `receive` waits for whichever direction is ready first and reports `Kind.Writable` for stream 0 when `sendData` can go on. Both peers can thus send large bodies at the same time with any window.
- A peer that sends requests but does not read the responses is held back. While 96 KiB or more are queued on a server, `receive` delivers no events. DATA alone does not reach this limit. A client always goes on receiving, so the two never wait for each other. Its queue holds the requests that the server has not taken yet. A server that answers one of them before it can have read it ends the connection with `Http2Error.Protocol`. The queue is therefore bounded by the size of the requests that are open at once, apart from the frames that `receive` adds and the requests that you cancel. An open request takes up to about 32 KiB for its fields. While `pending()` keeps growing, do not open more requests in place of canceled ones. The session reads ahead at most 1 MiB and then leaves further input to the transport. The queue stays small if you answer events as they arrive. Bound what you send on your own initiative, such as `ping` or informational responses.
- `flush` waits until the peer has taken everything and reads ahead meanwhile, up to the same 1 MiB. In a transfer that is large in both directions, let `receive` do the writing.
- While output is blocked, `receive`, `flush` and `shutdown` return `Http2Error.Timeout` after 30 seconds without progress, or after `setStallTimeoutMs(ms)`. The write timeout of the transport does not apply. Its read timeout applies when `receive` has nothing left to write.
- After the peer has ended its output, a session still delivers what is queued, and `receive` reports `Writable` as before. It fails once nothing is left to write.
- Over other transports, reading and writing wait for each other, with the timeouts of the transport. Keep `windowBytes` below what the transport buffers if both peers send large bodies.
- `transport()` borrows the transport to change timeouts or shut down TLS. Do not send or receive through it.
- `receiveInto(&mut event)` replaces the contents of one `Event.new(allocator)` and reuses its storage. `receive()` returns a new event each time.
- `receiveView(&mut event)` does the same without copying DATA. After a `Kind.Data` event, `payload()` borrows the received bytes from the input buffer until the next call that receives, and `event.data` stays empty. Prefer it for large bodies that you write, hash or copy elsewhere anyway.
- `respond(id, fields, body)` sends a final response and its body in one call. It returns the accepted length of the body. If that is all of it, the stream has ended on this side. Otherwise continue with `sendData`. A response to HEAD accepts the body without sending it. Statuses 204, 205 and 304 allow no body.
- After `Http2Error.Timeout` from `receive` or `flush`, a session over `TcpStream` keeps partial input and unsent output. Call it again to continue. A session over TLS can continue after a timeout with blocked output, but not after the read timeout of the stream.

### Upload a request

This example submits a body whenever both send windows have capacity. A successful `sendData` may accept only a prefix. It sets END_STREAM only after accepting the final byte. When blocked, process incoming frames before continuing. The loop returns the final HTTP status, consuming the response and discarding its body. Adapt the event dispatch for a shared connection.

```silk
import std.http.http2 as h2 { Session, Event, Field, Http2Error, Kind, Role, Limits }
import std.mem.allocator { AllocRef }
import std.tls { Client }

fn upload(a: AllocRef, tls: Client, authority: str, body: &[u8]) -> Result<u16, Http2Error> {
  var client = try Session<Client>.new(a, Role.Client, Limits.defaults(), tls)
  var fields: [4]Field = {
    { ":method", "POST", false }, { ":scheme", "https", false },
    { ":authority", authority, false }, { ":path", "/upload", false },
  }
  var id = try client.open(fields[..], body.len == 0)
  var event = Event.new(a)
  var pos: usize = 0
  var status: u16 = 0
  while (true) {
    if (pos < body.len && client.writable(id) != 0) {
      pos += try client.sendData(id, body[pos..], true)
      continue
    }
    try client.receiveInto(&mut event)
    if (event.kind == Kind.GoAway && event.stream < id) return .Err(.GoAway)
    if (event.stream != id) continue
    if (event.kind == Kind.Reset || event.kind == Kind.StreamError) return .Err(.Reset)
    if (event.kind == Kind.Headers) status = event.status()
    if (event.endStream) return .Ok(status)
  }
}
```

### Serve one connection

[std.http.serve](README.md#server) serves many connections on one thread with deadlines and fair shares. A `Session` can serve a single one, for example over a transport of your own. Use `Server.acceptWithAlpn` with only `h2` as the offered protocol. This example drains incoming request data and answers each completed stream with 204. Real servers should inspect the authority, method and route at `Kind.Headers`, keep per-request state keyed by `event.stream`, and release that state on cancellation or completion. The HTTP parser does not establish whether the server may serve a particular origin.

```silk
import std.http.http2 as h2 { Session, Event, Field, Http2Error, Kind, Role, Limits }
import std.mem.allocator { AllocRef }
import std.tls.server { Stream }

fn serve(a: AllocRef, tls: Stream) -> Result<bool, Http2Error> {
  var server = try Session<Stream>.new(a, Role.Server, Limits.defaults(), tls)
  var event = Event.new(a)
  var fields: [1]Field = { { ":status", "204", false } }
  while (true) {
    try server.receiveInto(&mut event)
    if (event.endStream) try server.sendHeaders(event.stream, fields[..], true)
    if (server.draining() && server.active() == 0) return server.shutdown(0)
  }
}
```

### Event loops

`tryReceive(&mut event)` never waits. It returns true with an event, or false once it can do no more without waiting. Only then wait for the socket. It works over a `TcpStream` and over TLS streams, whose handshake can be complete or still to be done after `Client.begin` or `Server.begin`. `tryReceiveView` leaves DATA to `payload()` like `receiveView`. Wait for exactly the directions that `wantsRead()` and `wantsWrite()` name. Ask them again after every call that sends, also one made outside the loop. `wantsRead()` is false while the session holds the peer back and after the end of the input, when the socket would stay readable. The loop sets the deadlines, since no timeouts apply. Calls that send never wait here either. Use `queueShutdown(code)` instead of `shutdown`, and go on until `pending()` is zero and `wantsWrite()` is false. During a TLS handshake output can wait for the socket to become readable.

```silk
import std.http.http2 { Session, Event, Http2Error }
import std.net { TcpStream }
import std.os.thread as os { PollFd }

fn drive(session: &mut Session<TcpStream>, event: &mut Event) -> Result<bool, Http2Error> {
  while (true) {
    while (try session.tryReceive(event)) {
      // Handle the event and send what is ready.
    }
    var ready: PollFd = { session.transport().fd(), 0, 0 }
    if (session.wantsRead()) ready.events |= os.POLLIN
    if (session.wantsWrite()) ready.events |= os.POLLOUT
    if (unsafe { os.poll(&mut ready, 1, 5000) } == 0) return .Err(.Timeout)
  }
}
```

Over TLS the descriptor is `session.transport().socket().fd()`. Use level-triggered readiness there. One call takes a bounded amount from the socket, so `tryReceive` can return false with input left in it, which an edge-triggered event would not announce again. Do not wait for a socket on the strength of `ready()` alone. It covers complete frames that the session has buffered, but a TLS stream can hold further input that the socket no longer announces. A loop that polls and then calls `receive` must flush and find both `ready()` and `transport().buffered()` false first.

### Other I/O arrangements

`Session` is a thin layer over `BufferedConnection`, which holds the same queue and read-ahead without a transport. Use it directly for transports with separate reader and writer. Its sending methods only add to the queue. Call `next(&mut event)` or `nextView` until it returns false, then `flush(writer)` and `fill(reader)`, which performs one read. After an error from `next`, call `flush` once more to deliver GOAWAY, then close.

A reader or writer that does not wait reports `IoError.WouldBlock` or `TimedOut`, which all methods return as `Http2Error.Timeout` without losing anything. Transports without these interfaces read into `room()`, report the length to `arrived(count)`, write from `unsent()` and report to `written(count)`. Report what was written before you call `next` on input that may answer it, since an answer to a request that is still queued ends the connection. `room()` is empty and `fill` does nothing while 1 MiB is unread. While the writer is blocked, keep reading but send no DATA once `full()` is true, which it is from 64 KiB on. `refuse(id)` makes `writable` return zero until `next` reports room for more. The connection ends with `Http2Error.Limit` when the frames that `next` itself queued in reply to the peer reach 256 KiB unsent. `next` returns false on a server while 96 KiB or more are pending.

### Event and lifecycle rules

- A client can call `open` multiple times before reading a response. Each call returns a distinct odd stream ID. A new connection can send requests at once. Wait for `peerSettings()` first to know the peer's limits, since it may refuse streams above them. The peer can reduce send credit after a request starts. `writable(id)` reports the current per-frame byte capacity, up to 16 KiB. `Session.sendData` can accept several frames at once.
- Each `receive` returns the event for one frame and queues or writes any required control frames.
- `Kind.Headers`, `Informational` and `Trailers` expose an owned `event.fields` in wire order. `event.fields.find(name)` borrows the first value of a lowercase name, and a client gets the status from `event.status()`. `Kind.Data` exposes an owned `event.data` with padding removed. A true `endStream` completes the peer's direction. Either direction may finish first. Replenishment is automatic as frames are delivered, so consume data promptly and bound any application queue.
- Use `sendHeaders` for server responses or final trailers. Supply lowercase header names. The request pseudo-fields precede regular headers. Use origin-form paths, or `*` for OPTIONS. Ordinary CONNECT and push are unsupported. For WebSockets see [extended CONNECT](#extended-connect). Mark credentials and other secrets as sensitive in each `Field`.
- `Kind.Reset` reports a peer cancellation. `Kind.StreamError` reports a rejected stream for which the library already wrote RST_STREAM. Both expose the wire error in `event.code` and leave other streams usable. Call `reset(id, code)` to cancel an active stream locally. An error returned from receive, compression or transport I/O terminates the connection, except for a timeout as described above. Close the transport in that case. A session first tries to send GOAWAY with the matching error code.
- `Kind.Settings` and `Writable` indicate possible new send capacity. A `Writable` event for stream 0 affects the whole connection. Its `event.code` is the number of bytes that the peer added, or 0 if the event reports room in the queue. `Kind.None` means continue reading. `ping` takes eight bytes and `Kind.Pong` returns them in `event.data`.
- `shutdown(code)` sends GOAWAY and prevents new work. A server ignores the streams that the client opened before it saw GOAWAY and completes the ones it had accepted. After `shutdown(0)`, a connection error still sends a second GOAWAY with its code. A peer's `Kind.GoAway` reports the last processed stream ID in `event.stream`, error code in `event.code`, and diagnostic bytes in `event.data`. Drop state for higher client stream IDs. Finish eligible streams and then close the transport.
- `Limits.defaults()` allows 100 concurrent streams, 16 MiB of received body per stream and a 65,535-byte initial stream window. Supply 1–1,024 streams and 1–2,147,483,647 window bytes. The connection window equals the stream window but is never below 65,535 bytes. With `startBytes` below `windowBytes` (0, the default, stands for the same), the peer may send only that much on a stream until `BufferedConnection.admit(id)` opens the whole window for it. Raise `windowBytes` to at least the bandwidth-delay product for large transfers over distant links. Each field section accepts 128 fields, 32 KiB compressed and decoded bytes and up to 256 fragments. The encoder uses at most 4 KiB of dynamic table storage. Set an application deadline and bounds on total connection work.

### Limits against floods

Exceeding these limits returns `Http2Error.Limit`. A session then sends GOAWAY with ENHANCE_YOUR_CALM. Users of `BufferedConnection` flush once more and close the transport.

- **Aborted streams.** A server accepts 1,000 streams that the client cancels or that are rejected for errors, then 100 more per second. Each stream that runs to completion restores one. A proxy therefore stays within the limit however busy it is, as long as it completes at least as many streams as it cancels. Call `limitResets(burst, perSecond)` to choose other values.
- **Frames without work.** Both roles accept 10,000 frames that carry no part of a message, then 1,000 per second. This covers PING, SETTINGS, PRIORITY, WINDOW_UPDATE, unknown types, empty DATA and header fragments, and frames for closed streams. Each header section, each DATA frame with content and each sent DATA frame restores four, except sent frames that the peer's window cuts below 64 bytes. A WINDOW_UPDATE of 1 KiB or more is free as long as the peer returns no more credit than it was sent DATA, so it can return credit in small steps and late.
- **Header sections.** A section can span 256 frames within the size limits above.

## One-shot responses and limits

- Close the connection after success or failure. The client uses stream 1, disables push, handles SETTINGS and PING acknowledgments and advertises receive windows of 1 MiB, which it replenishes. It supports continued header sections, padded data, informational responses and trailers. Use a session for multiplexing and uploads. Applications handle redirects and retries.
- `response.status` includes error statuses. `response.header(name)` borrows the first matching final header value. Use `response.headers.get(i)` and `response.trailers.get(i)` for repeated fields in wire order. The final section includes `:status`. `response.body()` borrows the collected DATA payload without padding. Content encodings are preserved.
- The client accepts up to 16,000 combined authority and target bytes, 16 KiB per frame, eight informational sections and 128 fields per section. Each field section has separate 32 KiB encoded and decoded limits. The decoded limit includes a 32-byte charge per field. The overhead budget is 1 MiB for frame headers, non-DATA payloads and DATA padding. The caller supplies a body limit in bytes. Duplicate content lengths, invalid pseudo-headers, uppercase field names and connection-specific headers are rejected.

## HPACK

[std.http.hpack](hpack.silk) implements RFC 7541 field blocks independently of network I/O. Use one `Encoder.new(a, tableBytes)` and one `Decoder.new(a, tableBytes, maxFields, maxBytes)` per connection. Initially HTTP/2 uses 4096 table bytes. Keep these contexts across blocks. `encodeInto` appends to an existing buffer and `decodeInto` reuses an existing `FieldBlock`. `plan` and `emit` are the two halves of `encodeInto`. Apply peer table limits to the encoder with `setMaximum` and acknowledged local table limits to the decoder. Discard the context after any error.

`encode(fields)` returns owned bytes using indexed references and literal strings. The standalone encoder uses raw strings by default. Use `setHuffman(true)` to compress literals when the encoded string is smaller. Every connection enables this automatically. Use `setSelective(true)` to index a new value of a name that is already in the dynamic table only once that value repeats. This keeps paths, entity tags and similar values from pushing out useful entries. Every connection enables it. Set `Field.sensitive` for secrets so the encoder always uses a never-indexed literal with raw strings. `decode(input)` accepts raw and Huffman strings and returns an owned `FieldBlock`. Borrow fields with `get(i)`. Names and values contain wire bytes. Compression alone does not enforce HTTP semantics.

The HPACK tables and algorithms are adapted from [Silk](https://github.com/silk-lang/silk/tree/2a50c925b/stdlib/silk/http) under its [MIT license](../LICENSE-silk).
