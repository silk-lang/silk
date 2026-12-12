# HTTP/2 and HPACK

Use [std.http.http2](http2.vel) for a single GET on a fresh HTTP/2 connection. The caller supplies a transport implementing `Reader` and `Writer`. The module performs no DNS, dialing or TLS setup. HTTP/1.x clients remain separate.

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

## Responses and limits

- Close the connection after success or failure. The client uses stream 1, disables push, handles SETTINGS and PING acknowledgments and replenishes both receive windows. It supports continued header sections, padded data, informational responses and trailers. Multiplexing, retries, redirects, uploads and server operation are outside the client API.
- `response.status` includes error statuses. `response.header(name)` borrows the first matching final header value. Use `response.headers.get(i)` and `response.trailers.get(i)` for repeated fields in wire order. The final section includes `:status`. `response.body()` borrows the collected DATA payload without padding. Content encodings are preserved.
- The client accepts up to 16,000 combined authority and target bytes, 16 KiB per frame, eight informational sections and 128 fields per section. Each field section has separate 32 KiB encoded and decoded limits. The decoded limit includes a 32-byte charge per field. The overhead budget is 1 MiB for frame headers, non-DATA payloads and DATA padding. The caller supplies a body limit in bytes. Duplicate content lengths, invalid pseudo-headers, uppercase field names and connection-specific headers are rejected.
- For split I/O, call `writeGet` on a fresh connection and create one `Exchange.new(a, maxBody)` and `Response.new(a)`. Read each frame with `readFrame` into a 16 KiB buffer. Call `exchange.consume(writer, header, buf[..header.length], &mut response)` until it returns true. Reuse the same response throughout. Stop at the first error. Control frames go to the supplied writer.
- For custom protocols, `FrameHeader.parse` accepts nine bytes and ignores the reserved stream bit. `FrameHeader.write` emits nine bytes and rejects stream IDs above 31 bits. `readFrame` enforces the destination capacity and `writeFrame` enforces the 24-bit wire length and flushes. The application enforces negotiated limits, payload rules and stream state when using these primitives directly.

## HPACK

[std.http.hpack](hpack.vel) implements RFC 7541 field blocks independently of network I/O. Use one `Encoder.new(a, tableBytes)` and one `Decoder.new(a, tableBytes, maxFields, maxBytes)` per connection. Initially HTTP/2 uses 4096 table bytes. Keep these contexts across blocks. Apply peer table limits to the encoder with `setMaximum` and acknowledged local table limits to the decoder. Discard the context after any error.

`encode(fields)` returns owned bytes, using indexed references and uncompressed literal strings. Set `Field.sensitive` for secrets so the encoder always uses a never-indexed literal. `decode(input)` accepts raw and Huffman strings and returns an owned `FieldBlock`. Borrow fields with `get(i)`. Names and values contain wire bytes. Compression alone does not enforce HTTP semantics.

The HPACK tables and algorithms are adapted from [Silk](https://github.com/silk-lang/silk/tree/2a50c925b/stdlib/silk/http) under its [MIT license](../LICENSE-silk).
