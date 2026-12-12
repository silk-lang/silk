# HTTP/2 and HPACK

Use [std.http.http2](http2.vel) for HTTP/2 client and server streams. The convenience function `get` handles one GET on a fresh connection. Use `Connection` for concurrent streams, uploads, trailers or responses. The caller supplies a transport implementing `Reader` and `Writer`. The module performs no DNS, dialing or TLS setup. HTTP/1.x clients remain separate.

## TLS

For HTTPS, verify the host and require ALPN `h2` before sending the connection preface. This example uses the [optional TLS provider](../tls/) and requires OpenSSL 3 with `-lssl -lcrypto`.

```vel
import std.http
import std.http.http2
import std.mem.allocator { AllocRef }
import std.tls { Client }

fn fetch(a: AllocRef) -> Result<http2.Response, http2.Http2Error> {
  socket := match http.dial("example.org", 443, 5000) {
    .Ok(s) => s, .Err(_) => { return .Err(.IoFailed); },
  };
  socket.setReadTimeoutMs(5000);
  socket.setWriteTimeoutMs(5000);
  protocols: [1]str = { "h2" };
  stream := match Client.connectWithAlpn(socket, "example.org", protocols[..]) {
    .Ok(s) => s, .Err(_) => { return .Err(.IoFailed); },
  };
  result := http2.get<Client>(a, &mut stream, "https", "example.org", "/", 1048576);
  _ := stream.shutdown();
  return result;
}
```

On plaintext TCP, use `http2.get<TcpStream>(a, &mut socket, "http", authority, target, maxBody)` only with a peer known to speak HTTP/2 immediately. Do not use HTTP/1.1 upgrade. For either transport, include the non-default port in the authority, start the target with `/`, and keep the authority consistent with the connected origin. The scheme argument controls the request pseudo-header only. The socket timeouts apply per operation. Apply an overall deadline separately.

## Persistent connections

Use one `Connection` per transport. Set socket timeouts and establish TLS with ALPN `h2` first. Both roles call `start(writer)` once. The client writes its preface and SETTINGS. The server writes SETTINGS and verifies the client's preface at the first `receive`. The protocol engine does no background I/O. Drive it in one task and retain the connection between messages.

### Upload a request

This example submits a body whenever both send windows have capacity. A successful `sendData` may accept only a prefix. It sets END_STREAM only after accepting the final byte. When blocked, process incoming frames before continuing. The loop returns the final HTTP status, consuming the response and discarding its body. Adapt the event dispatch for a shared connection.

```vel
import std.http.http2 as h2 { Connection, Field, Http2Error, Kind, Role, Limits }
import std.mem.allocator { AllocRef }
import std.tls { Client }
import std.text

fn upload(a: AllocRef, tls: &mut Client, authority: str, body: &[u8]) -> Result<u16, Http2Error> {
  client := try Connection.new(a, Role.Client, Limits.defaults());
  try client.start(tls);
  while (!client.peerSettings()) { _ := try h2.receive<Client>(&mut client, tls); }
  fields: [4]Field = {
    { ":method", "POST", false }, { ":scheme", "https", false },
    { ":authority", authority, false }, { ":path", "/upload", false },
  };
  id := try client.open(tls, fields[..], body.len == 0);
  pos: usize = 0;
  status: u16 = 0;
  while (true) {
    if (pos < body.len && client.writable(id) != 0) {
      pos += try client.sendData(tls, id, body[pos..], true);
      continue;
    }
    event := try h2.receive<Client>(&mut client, tls);
    if (event.kind == Kind.GoAway && event.stream < id) return .Err(.GoAway);
    if (event.stream != id) continue;
    if (event.kind == Kind.Reset || event.kind == Kind.StreamError) return .Err(.Reset);
    if (event.kind == Kind.Headers) {
      field := match event.fields.get(0) { .Some(f) => f, .None => { return .Err(.InvalidHeader); }, };
      status = match text.parseU64(field.value) { .Some(n) => (u16)n, .None => { return .Err(.InvalidHeader); }, };
    }
    if (event.endStream) return .Ok(status);
  }
  return .Err(.Protocol);
}
```

### Serve concurrent requests

Use `Server.acceptWithAlpn` with only `h2` as the offered protocol. This example drains incoming request data and answers each completed stream with 204. Real servers should inspect the authority, method and route at `Kind.Headers`, keep per-request state keyed by `event.stream`, and release that state on cancellation or completion. The HTTP parser does not establish whether the server may serve a particular origin.

```vel
import std.http.http2 as h2 { Connection, Field, Http2Error, Kind, Role, Limits }
import std.mem.allocator { AllocRef }
import std.tls { Stream }

fn serve(a: AllocRef, tls: &mut Stream) -> Result<bool, Http2Error> {
  server := try Connection.new(a, Role.Server, Limits.defaults());
  try server.start(tls);
  fields: [1]Field = { { ":status", "204", false } };
  while (true) {
    event := try h2.receive<Stream>(&mut server, tls);
    if (event.endStream) try server.sendHeaders(tls, event.stream, fields[..], true);
    if (server.draining() && server.active() == 0) return server.shutdown(tls, 0);
  }
  return .Ok(true);
}
```

### Event and lifecycle rules

- A client can call `open` multiple times before reading a response. Each call returns a distinct odd stream ID. Respect peer SETTINGS limits by waiting for `peerSettings()` on new connections. The peer can reduce send credit after a request starts. `writable(id)` reports the current per-frame byte capacity, up to 16 KiB.
- Each `receive<T>(&mut conn, transport)` reads one frame and writes any required control frames. For split I/O call `conn.readPreface(reader)` once, then pass each `readFrame` result and the matching payload to `conn.consume(writer, header, payload)`. Preserve the same reader and writer for the life of the connection.
- `Kind.Headers`, `Informational` and `Trailers` expose an owned `event.fields` in wire order. `Kind.Data` exposes an owned `event.data` with padding removed. A true `endStream` completes the peer's direction. Either direction may finish first. Replenishment is automatic as frames are delivered, so consume data promptly and bound any application queue.
- Use `sendHeaders` for server responses or final trailers. Supply lowercase header names. The request pseudo-fields precede regular headers. Use origin-form paths, or `*` for OPTIONS. CONNECT, extended CONNECT and push are unsupported. Mark credentials and other secrets as sensitive in each `Field`.
- `Kind.Reset` reports a peer cancellation. `Kind.StreamError` reports a rejected stream for which the library already wrote RST_STREAM. Both expose the wire error in `event.code` and leave other streams usable. Call `reset(writer, id, code)` to cancel an active stream locally. An error returned from receive, compression or transport I/O terminates the connection. Close the transport in that case.
- `Kind.Settings` and `Writable` indicate possible new send capacity. A `Writable` event for stream 0 affects the whole connection. `Kind.None` means continue reading. `ping` takes eight bytes and `Kind.Pong` returns them in `event.data`.
- `shutdown(writer, code)` sends GOAWAY and prevents new work. A peer's `Kind.GoAway` reports the last processed stream ID in `event.stream`, error code in `event.code`, and diagnostic bytes in `event.data`. Drop state for higher client stream IDs. Finish eligible streams and then close the transport.
- `Limits.defaults()` allows 100 concurrent streams, 16 MiB of received body per stream and a 65,535-byte initial stream window. Supply 1–1,024 streams and 1–2,147,483,647 window bytes. Each field section accepts 128 fields, 32 KiB compressed and decoded bytes and up to 256 fragments. The encoder uses at most 4 KiB of dynamic table storage. Set an application deadline and bounds on total connection work.

## One-shot responses and limits

- Close the connection after success or failure. The client uses stream 1, disables push, handles SETTINGS and PING acknowledgments and replenishes both receive windows. It supports continued header sections, padded data, informational responses and trailers. Use the persistent API above for multiplexing and uploads. Applications handle redirects and retries.
- `response.status` includes error statuses. `response.header(name)` borrows the first matching final header value. Use `response.headers.get(i)` and `response.trailers.get(i)` for repeated fields in wire order. The final section includes `:status`. `response.body()` borrows the collected DATA payload without padding. Content encodings are preserved.
- The client accepts up to 16,000 combined authority and target bytes, 16 KiB per frame, eight informational sections and 128 fields per section. Each field section has separate 32 KiB encoded and decoded limits. The decoded limit includes a 32-byte charge per field. The overhead budget is 1 MiB for frame headers, non-DATA payloads and DATA padding. The caller supplies a body limit in bytes. Duplicate content lengths, invalid pseudo-headers, uppercase field names and connection-specific headers are rejected.
- For split I/O, call `writeGet` on a fresh connection and create one `Exchange.new(a, maxBody)` and `Response.new(a)`. Read each frame with `readFrame` into a 16 KiB buffer. Call `exchange.consume(writer, header, buf[..header.length], &mut response)` until it returns true. Reuse the same response throughout. Stop at the first error. Control frames go to the supplied writer.
- For custom protocols, `FrameHeader.parse` accepts nine bytes and ignores the reserved stream bit. `FrameHeader.write` emits nine bytes and rejects stream IDs above 31 bits. `readFrame` enforces the destination capacity and `writeFrame` enforces the 24-bit wire length and flushes. The application enforces negotiated limits, payload rules and stream state when using these primitives directly.

## HPACK

[std.http.hpack](hpack.vel) implements RFC 7541 field blocks independently of network I/O. Use one `Encoder.new(a, tableBytes)` and one `Decoder.new(a, tableBytes, maxFields, maxBytes)` per connection. Initially HTTP/2 uses 4096 table bytes. Keep these contexts across blocks. Apply peer table limits to the encoder with `setMaximum` and acknowledged local table limits to the decoder. Discard the context after any error.

`encode(fields)` returns owned bytes using indexed references and literal strings. The standalone encoder uses raw strings by default. Use `setHuffman(true)` to compress literals when the encoded string is smaller. `Connection` and `writeGet` enable this automatically. Set `Field.sensitive` for secrets so the encoder always uses a never-indexed literal with raw strings. `decode(input)` accepts raw and Huffman strings and returns an owned `FieldBlock`. Borrow fields with `get(i)`. Names and values contain wire bytes. Compression alone does not enforce HTTP semantics.

The HPACK tables and algorithms are adapted from [Silk](https://github.com/silk-lang/silk/tree/2a50c925b/stdlib/silk/http) under its [MIT license](../LICENSE-silk).
