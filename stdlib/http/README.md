# HTTP and WebSocket

Use `std.http` for HTTP/1.x over [TCP](../net) or existing `Reader` and `Writer` transports. The optional [std.http.https](https.vel) module uses the [TLS client](../tls/mod.vel) and requires OpenSSL 3 with `-lssl -lcrypto`.

## Client

```vel
import std.http as http { HttpError }
import std.mem.allocator { AllocRef }

fn checkStatus(a: AllocRef, address: str) -> Result<u16, HttpError> {
  response := try http.get(a, address);
  info := try response.head();
  return .Ok(info.status);
}
```

- `http.get(a, address)` accepts plaintext HTTP URLs. Use `https.get` for HTTPS. The clients reject embedded user information and escaped host names. They preserve query escapes and omit fragments. Supply ASCII domain names, numeric IPv4 or bracketed IPv6.
- `http.request(a, method, address, contentType, body, options)` takes `http.Options.defaults()` or explicit limits. The defaults are 16 MiB decoded transfer body and 10 seconds per connection attempt or socket I/O call. System DNS lookup is blocking. Set an application deadline separately when needed.
- The client returns the final response, including redirects and error statuses. It tries up to 16 resolved addresses in order and opens one connection per request. There is no automatic retry after connection, redirect handling, proxy, cookie jar, content decompression, connection pooling or HTTP/2.
- A `Message` owns its head and body. `body()` returns borrowed bytes. `head()` returns a borrowed parsed view. Keep the message alive while using either. Use `header(name)` for the first case-insensitive match or `headers().next()` on an iterator for every field in wire order.

## Serve a connection

```vel
import std.http as http { HttpError }
import std.net { TcpStream }
import std.mem.allocator { AllocRef }
import std.text

fn reply(a: AllocRef, stream: &mut TcpStream) -> Result<bool, HttpError> {
  stream.setReadTimeoutMs(5000);
  stream.setWriteTimeoutMs(5000);
  request := try http.readRequest(a, stream, 4096);
  info := try request.head();
  return http.writeResponse(stream, 200, "OK", "text/plain", "Hello", text.eq(info.method, "HEAD"));
}
```

- Accept connections with `TcpListener`. Process one exchange, then close the connection on both success and error. The readers can discard read-ahead. For a HEAD response, supply the normal representation and set the final argument to true to send only headers.
- `writeRequestWithHeaders` and `writeResponseWithHeaders` accept a borrowed slice of `Header` in place of the content type. These functions validate header names and values before writing. The writer reserves framing, host and connection headers. The cumulative application field budget is 12,000 bytes.
- `parseRequest` and `parseResponse` parse a borrowed head from an input slice without consuming the body. `Head.bytes` is the payload offset. `Incomplete` means more data may be needed. The parser accepts HTTP/1.0 and HTTP/1.1 origin-form requests. Duplicate lengths, conflicting transfer framing, obsolete line folding and invalid host fields are rejected.
- `readRequest` and `readResponse` bound the decoded body and each head (32 KiB). They handle Content-Length, chunked framing and close-delimited responses. The reader accepts up to eight interim responses. It skips chunk extensions and validates then discards trailers. The limits are 4 KiB per chunk-size line, 1 MiB for all chunk-size lines and 32 KiB of trailers. Expect requests, tunnel establishment and switching protocols require separate handling.

## WebSocket

Use [std.http.websocket](websocket.vel) for RFC 6455 upgrades and unfragmented frames. Name the local role in every call.

1. The client calls `writeClientUpgrade`, retains the key, calls `readUpgrade` with `Role.Client` and checks `verifyServerUpgrade`.
2. The server calls `readUpgrade` with `Role.Server`, checks origin, path and authorization, and calls `writeServerUpgrade`. The upgrade helper reads exactly the head. Prefer a buffered reader and continue reading from that same reader.
3. `writeFrame` generates an OS-random mask for every client frame. `readFrame` writes into caller storage and returns the opcode and decoded length. Consume only that prefix. Handle ping, pong and close in application code. Close the transport after any frame error or failed upgrade.

The helpers support text, binary, ping, pong and close frames. They reject fragmentation, extensions, negotiated subprotocols, invalid masking direction and invalid text. Application code manages the session and close handshake.
