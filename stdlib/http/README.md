# HTTP and WebSocket

Use `std.http` for HTTP/1.x over [TCP](../net) or existing `Reader` and `Writer` transports. The optional [std.http.https](https.vel) module uses the [TLS client](../tls/mod.vel) and requires OpenSSL 3 with `-lssl -lcrypto`.

For multiplexed streams, uploads and HTTP/2 server responses, see [HTTP/2 and HPACK](HTTP2.md).

## Client

```vel
import std.http as http { HttpError }
import std.mem.allocator { AllocRef }

fn checkStatus(a: AllocRef, address: str) -> Result<u16, HttpError> {
  var response = try http.get(a, address)
  var info = try response.head()
  return .Ok(info.status)
}
```

- `http.get(a, address)` accepts plaintext HTTP URLs. Use `https.get` for HTTPS. The clients reject embedded user information and escaped host names. They preserve query escapes and omit fragments. Supply ASCII domain names, numeric IPv4 or bracketed IPv6.
- `http.request(a, method, address, contentType, body, options)` takes `http.Options.defaults()` or explicit limits. The defaults are 16 MiB decoded transfer body and 10 seconds per connection attempt or socket I/O call. System DNS lookup is blocking. Set an application deadline separately when needed.
- The client returns the final response, including redirects and error statuses. It tries up to 16 resolved addresses in order and opens one connection per request. The client leaves retry, proxy selection and cookies to the application. Use [content coding](#content-coding) to decode a compressed representation. Use [international URL conversion](../url/) before making a request with a Unicode domain.
- A `Message` owns its head and body. `body()` returns borrowed bytes. `head()` returns a borrowed parsed view. Keep the message alive while using either. Use `header(name)` for the first case-insensitive match or `headers().next()` on an iterator for every field in wire order. `info.persistent`, `info.expect` and `info.fieldCount` summarize the fields without another pass.

## Content coding

Import [`std.http.content`](content.vel) when you want to advertise, decode or serve compressed representations. The default HTTP modules deliver body bytes after transfer framing and do not include compression tables.

```vel
import std.http as http { Header, Message, HttpError }
import std.http.pool
import std.http.content
import std.mem.allocator { AllocRef }

fn compressed(a: AllocRef, address: str) -> Result<Message, HttpError> {
  var client = pool.plain(a, http.Options.defaults(), pool.Limits.defaults())
  var fields: [1]Header = { { "Accept-Encoding", content.ACCEPT_ENCODING } }
  return client.request("GET", address, fields[..], "")
}

fn unpack(a: AllocRef, msg: &Message, output: &mut [u8], scratch: &mut [u8])
    -> Result<usize, content.ContentError> {
  return content.decodeMessage(a, msg, false, output, scratch)
}
```

- `decodeMessage` accepts a complete HTTP/1.x message. Set `headOnly` to true for responses to HEAD. For HTTP/2, use `Plan.fromFields(&response.headers, response.status, headOnly)` and call `plan.decode(a, response.body(), output, scratch)`. Pass status zero for a request. The original message and its headers remain unchanged.
- `Plan.fromHead` and `Plan.fromFields` combine repeated Content-Encoding fields in wire order, with at most four entries. `Plan.parse(value)` accepts one explicit list. Decoding runs in reverse. Supported codings are gzip including x-gzip, zlib-wrapped deflate, br, zstd and identity. Identity skips a decoder. Coded partial responses with status 206 return `PartialContent`. Responses without a body skip decoding.
- Input, output and scratch must be disjoint. Use only the returned prefix of output. Zero or one decoder requires no scratch. For multiple layers, output and scratch alternate as destinations. Allow for intermediate sizes as well as the final size. The transport's body limit applies to the compressed payload. Set a separate limit by choosing the output and scratch sizes before decoding. Discard partial data after any error. The gzip and deflate decoders report both malformed and oversized streams as `DecodeFailed`. See [codec limits](../compress/).
- To negotiate a response, call `Preferences.fromHead(&requestHead)` or `Preferences.fromFields(&fields)`, then `prefs.select(available)` with a slice of `Coding` in server preference order. A missing Accept-Encoding permits all options. An empty field permits only identity. Explicit quality factors override the wildcard. Duplicate supported names and malformed weights are errors. Include `Coding.Identity` for an uncompressed fallback. If no option is acceptable the result is `NotAcceptable`.
- Use `content.encode(coding, input, output)` for a complete representation. Give the HTTP writer only the returned prefix. Emit `Content-Encoding` with `content.name(coding)` for a compressed body and include `Vary: Accept-Encoding` when negotiating.

## Reuse HTTP/1.1 connections

```vel
import std.http
import std.http.pool
import std.mem.allocator { AllocRef }

fn fetch(a: AllocRef, address: str) -> Result<http.Message, http.HttpError> {
  var client = pool.plain(a, http.Options.defaults(), pool.Limits.defaults())
  return client.getFollowing(address, 3)
}
```

Use `https.pool(a, options, limits)` for verified HTTPS. Keep the client alive across calls. Each pool uses one scheme and one trust policy. Requests are synchronous. The default limits retain up to eight idle streams for 30 seconds each, keyed by case-insensitive host name and effective port. Set either limit to zero to disable caching. Expiry runs before acquisition or on `prune()`. Call `clear()` to close idle streams immediately.

- `client.get(address)` and `client.request(method, address, fields, body)` return redirects to the caller. `getFollowing(address, maxRedirects)` follows 301, 302, 303, 307 and 308 for same-origin GETs only. A change of scheme, host or effective port returns `Unsupported`. The client rejects embedded credentials, duplicate Location fields and empty Location values. A missing Location ends the chain. The limit counts redirects after the initial request.
- The pool discards streams on failure, explicit closure, unfamiliar connection options, HTTP/1.0, EOF framing or unexpected read-ahead. The pool never retries a transmitted request. Decide whether a retry is safe for the operation.
- The pool checks a connection that has been idle for more than 100 microseconds before it sends anything. One that the peer closed, or on which bytes arrived without a request, is replaced by a new connection. TLS session tickets do not count as such bytes. A call can still fail if the peer closes at that very moment, and bytes that arrive within those 100 microseconds can go unnoticed. For a pool with another connector, install such a check with `client.checkIdle(silent)`. Without one, idle connections are reused unchecked.
- `client.getInto(&mut msg, address)` and `client.requestInto(&mut msg, method, address, fields, body)` store the response in a message made with `Message.new(a)` and reuse its storage. Pass the same message to every call to avoid allocating for each response. The message keeps the capacity of the largest response it has held. After an error it is empty. Copy or `takeBody` anything you need before the next call.
- The pool sends a request head together with a body of up to about 32 KiB in one write. A longer body takes a second write. The pool remembers the last address, so repeating one skips URL parsing.
- `http.dialExclusive(host, port, timeoutMs)` is the connector for plaintext pools and WebSocket clients. It applies the timeout and calls [`useKernelTimeouts`](../net). Use `http.dial` for a stream whose descriptor you share with an event loop.
- Set bounds on body sizes, network timeouts and allowed destinations before accepting external URLs. A same-origin policy alone does not make an arbitrary initial address safe.

## Many requests at once

[std.http.multi](multi.vel) runs many plaintext HTTP/1.1 requests from one thread over reused connections. [std.http.multi_https](multi_https.vel) does the same over TLS.

```vel
import std.http as http { HttpError }
import std.http.multi { Completion, Limits, Multi }
import std.mem.allocator { AllocRef }

fn countOk(a: AllocRef, addresses: &[str]) -> Result<usize, HttpError> {
  var client = try Multi.new(a, Limits.defaults())
  for (var i: usize = 0; i < addresses.len; i++) _ = try client.get(addresses[i], @cast<u64>(i))
  var done = Completion.new(a)
  var count: usize = 0
  while (client.next(&mut done, -1)) {
    match done.head() {
      .Ok(info) => { if (info.status == 200) count++ },
      .Err(_) => {},
    }
  }
  return .Ok(count)
}
```

- `submit(method, address, fields, body, token)` starts a request and `get(address, token)` is short for a GET. Both copy what they still need and return without waiting for the peer. An error from them means that nothing was sent. An address with the other scheme returns `Unsupported`.
- `next(&mut done, waitMs)` waits for the next request to complete or fail. The order is that of completion. `done.token` is the value you gave to `submit`, `done.head()` returns the error of a failed request, and `done.response` holds the whole response. Pass the same `Completion` each time to reuse its storage. Create it with the allocator of the client if you can: with any other one, `next` copies each response, because neither side keeps storage of the other. `next` returns false when nothing is pending or `waitMs` has passed. You can submit further requests between calls. The network makes progress only inside `next`.
- `submit` returns a ticket. `cancel(ticket)` gives up the request and closes its connection. It returns false if `next` has already reported the request.
- `Limits.perHost` caps the connections to one host name and port. Further requests wait in line, without a bound, so check `pending()` before you submit more. `maxIdle` and `idleMs` control reuse. `timeoutMs` covers the time from `submit` to the complete response, including the wait in line. `connectMs` applies to each address and includes the TLS handshake. `maxBody` limits each decoded body. A connection keeps at most 64 KiB of response storage for its next request.
- Connections are reused under the rules of the pool above, including its check of idle ones. A request that fails after a part of it was sent is never sent again.
- The system can only look up names in a call that blocks, so each name takes a thread of its own for that time, at most 16 at once for each client. Everything else goes on meanwhile. The time counts towards `timeoutMs` and not towards `connectMs`. A lookup cannot be ended early: it may run on after its request has failed or the client is gone. Its result serves new connections to the same host for 5 seconds. A connection attempt tries only the addresses that were known when it began. If a later lookup fails while a connection to the host works, requests to it go on with the earlier addresses. A lookup that fails for lack of file descriptors closes idle connections and tries again.
- A response that arrived in time is delivered even if you call `next` after its timeout. A failed connection attempt fails only a request that was submitted before the attempt began.
- A `Multi` belongs to one thread at a time. Use one for each thread to spread the load.

For HTTPS, link OpenSSL 3 with `-lssl -lcrypto` and open the client with a function. Everything else stays the same.

```vel
import std.http { HttpError }
import std.http.multi_https as https { ClientOptions, Limits, Multi }
import std.mem.allocator { AllocRef }

fn internal(a: AllocRef, caFile: str) -> Result<Multi, HttpError> {
  var options = ClientOptions.defaults()
  options.caFile = .Some(caFile)
  return https.openWith(a, Limits.defaults(), &options)
}
```

- `https.open(a, limits)` trusts the default CA certificates. `https.openWith` takes the [options of the TLS client](../tls), which it copies. They apply to every connection of that client, so use one client for each trust configuration. Certificates and host names are verified as in `https.get`, and sessions are resumed in the same way. A peer that fails verification completes the request with `UntrustedPeer`, and any other failed handshake with `TlsFailed`. Neither tries another address.
- Handshakes make progress only inside `next`, like everything else, and `connectMs` keeps running while you stay away. With a negative `connectMs`, a peer that never answers the handshake holds one of the `perHost` connections indefinitely.
- An idle connection stays usable when the peer sends session tickets or changes keys. It is closed when application data or a close notification arrives. A response without a length must end with a close notification, or the request fails.
- The client leaves one file descriptor of the process free, because a handshake can read trust files. It checks this before it contacts a peer. If no more connections can be opened, requests wait for one to the same host to become free.

## Serve a connection

```vel
import std.http as http { HttpError }
import std.net { TcpStream }
import std.mem.allocator { AllocRef }
import std.text

fn reply(a: AllocRef, stream: &mut TcpStream) -> Result<bool, HttpError> {
  stream.setReadTimeoutMs(5000)
  stream.setWriteTimeoutMs(5000)
  var request = try http.readRequest(a, stream, 4096)
  var info = try request.head()
  return http.writeResponse(stream, 200, "OK", "text/plain", "Hello", text.eq(info.method, "HEAD"))
}
```

- Accept connections with `TcpListener`. Process one exchange, then close the connection on both success and error. The one-shot readers can discard read-ahead. For a HEAD response, supply the normal representation and set the final argument to true to send only headers.
- `writeRequestWithHeaders` and `writeResponseWithHeaders` accept a borrowed slice of `Header` in place of the content type. These functions validate header names and values before writing. The writer reserves framing, host and connection headers. The cumulative application field budget is 12,000 bytes.
- `parseRequest` and `parseResponse` parse a borrowed head from an input slice without consuming the body. `Head.bytes` is the payload offset. `Incomplete` means more data may be needed. The parser accepts HTTP/1.0 and HTTP/1.1 origin-form requests. Duplicate lengths, conflicting transfer framing, obsolete line folding and invalid host fields are rejected.
- For a head that is still arriving, call `head.resumeRequest(bytes, &mut seen)` or `head.resumeResponse` from [std.http.head](head.vel) after each read. Start `seen` at zero and pass the whole head so far each time. Only the new bytes are checked until the head is complete. `Incomplete` asks for more input and every other error is final. A bare LF fails at once with `InvalidFraming`. To keep a parsed head after its buffer moves, store `head.layout()` and restore it with `layout.over(bytes)`.
- `readRequest` and `readResponse` bound the decoded body and each head (32 KiB). They handle Content-Length, chunked framing and close-delimited responses. The reader accepts up to eight interim responses. It skips chunk extensions and validates then discards trailers. The limits are 4 KiB per chunk-size line, 1 MiB for all chunk-size lines and 32 KiB of trailers. Expect requests, tunnel establishment and switching protocols require separate handling.

- The writers validate the whole head first. They send it with as much of the body as fits, in one write when the message is small. Any `Writer` benefits. `message.RequestHead.check(...)` and its `send` method accept a caller-owned buffer for formatting, and `message.readResponseInto(&mut msg, buffer, stream, maxBody, headOnly)` reads through one.

For persistent HTTP/1.1 use one `std.http.message.RequestReader.new()` per connection. Read each request with `reader.next(a, stream, maxBody)` to preserve pipelined input. Reply in order with `message.sendResponse(stream, status, reason, fields, body, headOnly, keepAlive)`. Set `keepAlive` only if `request.allowsReuse()` and you intend to process another request. Close after any error or nonpersistent exchange. Limit requests per connection and set socket timeouts. `reader.beginInto(stream, &mut msg)` and `reader.finishInto(stream, &mut msg, maxBody)` split the head from the body and reuse one message.

## HTTP/1.1 server

Use [std.http.server](server.vel) on an accepted stream that implements both `Reader` and `Writer`. Set deadlines on the transport. Each connection handles requests in order and keeps any bytes read ahead for the next request.

```vel
import std.http.server { Connection, Limits }
import std.http { Header, HttpError }
import std.net { TcpStream }
import std.mem.allocator { AllocRef }

fn serve(a: AllocRef, stream: &mut TcpStream) -> Result<usize, HttpError> {
  var connection = Connection.new(Limits.defaults())
  var headers: [1]Header = { { "Content-Type", "text/plain" } }
  while (true) {
    var request = match try connection.next(a, stream) {
      .Some(req) => req,
      .None => { break },
    }
    if (request.body().len > 0) {
      try connection.reply(stream, 200, "OK", headers[..], request.body(), false)
    } else {
      try connection.reply(stream, 200, "OK", headers[..], "hello", false)
    }
  }
  return .Ok(connection.requests())
}
```

`Limits.defaults()` caps each request body at 1 MiB and allows 100 header fields and 100 requests per connection. The wire head limit is 32 KiB. `next` handles `Expect: 100-continue`, flushing the interim response only after checking the fields and any declared body length. Chunked bodies are bounded during decoding. A rejected request can receive 400, 413, 417 or 431. Drop the stream on any error.

Call `reply` exactly once for each request. For HEAD, supply the representation you would send for GET. The server writes its length and omits the body. Set the final argument to true to end the connection after this reply. `next` returns `None` on clean EOF or when reuse ends. `nextInto(stream, &mut msg)` reuses the storage of one message and returns false instead of `None`.

For custom admission logic, call `RequestReader.begin` and inspect `pending.head()`. Only after accepting a request with a continue expectation, call `message.writeContinue` and then `pending.finish(stream, maxBody)`. For other accepted requests call `finish` directly. Rejecting an upload without consuming it requires closing the connection.

## Event-loop server

Use [std.http.serve](serve.vel) to serve many connections per thread. One port accepts HTTP/1.1, WebSocket upgrades and cleartext HTTP/2 from clients that start with it. For HTTPS see [TLS on the event loop](#tls-on-the-event-loop).

```vel
import std.http.serve { Handler, Header, HttpError, Options, Request, Response, Server, Stop }
import std.mem.allocator { SyncAllocRef }
import std.net { Endpoint }
import std.text

struct Hello {}

impl Handler for Hello {
  fn handle(self: &mut Self, request: &Request, response: &mut Response) -> Result<bool, HttpError> {
    var fields: [1]Header = { { "Content-Type", "text/plain" } }
    if (text.eq(request.path(), "/echo")) {
      return response.send(200, "OK", fields[..], request.body())
    }
    return response.send(200, "OK", fields[..], "hello")
  }
}

fn serve(a: SyncAllocRef, stop: &Stop) -> bool {
  var server = match Server.bind(a, Endpoint.loopback(8080), 1, Options.defaults()) {
    .Ok(s) => s,
    .Err(_) => { return false },
  }
  var hello: Hello = {}
  return match server.run(&mut hello, stop) { .Ok(_) => true, .Err(_) => false, }
}
```

- `run` serves on the calling thread. For several threads, pass their number to `bind` and give `runWorkers` a slice with one handler per thread. A handler stays on its thread, so it needs no locks for what it owns. Linux spreads connections over the threads by itself. Elsewhere the threads share one listener.
- **A handler must not block.** It holds up every other connection of its thread, so leave slow work to threads of your own service or serve it with [std.http.server](server.vel). Connections with something to do are served in the order of arrival. Each gets about 10 ms at most and then goes behind the others, however much it asks for. A handler that has begun is never interrupted. New connections wait in a queue of their own until the head of their first request is there, which with TLS includes the handshake. While both queues have entries, each gets half of the time, or new connections three quarters if they have waited longer. A flood of new connections therefore cannot hold up established ones for long, nor the other way round. A handler that takes longer than 50 ms counts as 50 ms in this, so the others do not wait for as long once more.
- `request` borrows from the buffers of the server. Copy anything that must outlive the call. The compiler does not catch a borrowed `str` that is stored in the handler.
- Send exactly one reply. A handler that returns without one causes status 500 and ends the connection. The field rules of `sendResponse` apply, and HEAD works as in the HTTP/1.1 server above. The server adds Content-Length and, unless `options.date` is false or you supply one, Date.
- `send` accepts any borrowed body and copies what the socket does not take at once. `sendStatic` and `sendShared` never copy a long body. `sendOwned` takes over a buffer. `body()` returns a reusable buffer to write into, which `sendBody` sends.
- To stop, call `request()` on the `Stop` from any thread. The server takes the connections that already wait in its listeners, as far as `maxConnections` allows, and closes the listeners. If new ones keep arriving, it stops taking them after half of `options.stopMs`. It tells HTTP/2 clients that it accepts no more requests, answers the requests that have begun and returns within `options.stopMs`, plus the time that a running handler takes. What a slow client has not read by then can be lost. Threads that share a listener, as on macOS and Windows, keep it open until the stop ends, so clients that connect during it wait and are then reset.

`Options.defaults()` allows 1 MiB per request body, 100 fields, 65,536 connections per thread and any number of requests per connection. `headMs` bounds the time for a whole request head, `idleMs` the pause between requests. `bodyMs` and `writeMs` apply to each 16 KiB, so a slow peer survives only if it makes progress. Input that has arrived by its deadline counts even if the server was too busy to read it. While a peer does not read its responses the server reads no more of its requests. Without a free descriptor the server pauses accepting until a connection closes or 100 ms have passed.

### WebSocket on the event loop

Implement `SocketHandler` instead of `Handler` and call `runSockets` or `runSocketWorkers`. `handle` answers requests as before and accepts a socket with `response.upgrade(request, protocol, tag)`. Check the origin and credentials first. `opened`, `message` and `closed` then follow for that socket.

```vel
import std.http.serve { HttpError, Opcode, Request, Response, Socket, SocketHandler }
import std.collections { Vec }

struct Room {
  members: Vec<u64>,
}

impl SocketHandler for Room {
  fn handle(self: &mut Self, request: &Request, response: &mut Response) -> Result<bool, HttpError> {
    return response.upgrade(request, "", 0)
  }
  fn opened(self: &mut Self, socket: &mut Socket) { _ = self.members.push(socket.id()) }
  fn message(self: &mut Self, socket: &mut Socket, op: Opcode, data: &[u8]) {
    for (var i: usize = 0; i < self.members.len(); i++) _ = socket.sendTo(self.members.asSlice()[i], op, data)
  }
  fn closed(self: &mut Self, socket: &mut Socket) {
    for (var i: usize = 0; i < self.members.len(); i++) {
      if (self.members.asSlice()[i] == socket.id()) {
        _ = self.members.swapRemove(i)
        return
      }
    }
  }
}
```

- Messages arrive whole, up to `options.maxMessage`. Storage for a message in fragments grows with what has arrived. The server answers Ping and Close, sends a Ping after `idleMs` of silence and closes a socket that does not react within `headMs`.
- `send` queues a frame for this socket. `sendTo` reaches another socket of the same thread by its `id()`. What it sends to one socket in quick succession goes out together. A receiver that falls behind by more than `options.maxBacklog` is disconnected. Sockets of other threads are out of reach.
- Frames from `sendTo` keep their order, and so do those from `send`. A frame that the receiver sends itself can overtake earlier ones from `sendTo`. Use `sendTo` for both, also with the socket's own `id()`, if a client needs one order.
- `socket.tag` is a number of your own that stays with the socket. `close(code, reason)` starts the closing handshake. The client then has two seconds to answer, whatever else it sends.
- There is no compression.

### HTTP/2 on the event loop

The same handler answers HTTP/2 requests. `request.header("Host")` finds the authority. `response.upgrade` returns `Unsupported`. Set `options.http2` to false to refuse the protocol.

- Some clients, such as Go's, send each cookie as a field of its own over HTTP/2. A request with about 90 cookies can then exceed the default `maxFields` and get 431. More than 128 fields end the connection.
- A body that exceeds `maxBody` resets its stream. All unfinished bodies of a connection together may take four times `maxBody`. An upload beyond that is reset with REFUSED_STREAM. Many clients then repeat it a few times, but none can repeat a body that it streams. Raise `maxBody` if clients send many large bodies at once.
- Responses that wait for the peer may hold 4 MiB of copied or owned bodies per connection, not counting the largest one. Beyond that, further requests of the connection wait. `sendStatic` and `sendShared` bodies do not count.
- Requests that share a connection also share its turn, while each direct client has one of its own. A proxy in front of a busy server should therefore spread its requests over more connections.
- Responses share the credit of the connection in turn, a piece of 16 KiB each. A new one starts behind those that wait. A response whose own window is empty is paused and leaves the others alone. The server handles new requests, uploads and resets between the pieces. They are behind only what the socket has already taken, which can be some megabytes if the client allows large windows.
- `writeMs` bounds the time for which the peer pauses a response, without the time that it waits for others. If the peer may not have read all it was sent, or if it is uploading, the server first sends a PING, and the response gets another `writeMs` from the answer on. The answer can wait behind the uploads, so they count as progress until it is there. Afterwards the server resets the stream with `CANCEL` and serves the others on. It does the same with all responses that wait for the connection if the peer gives that no credit for `writeMs`, and with the unfinished request bodies of a connection if none of them advances for `bodyMs`. The credit for more of a body can wait behind responses that the peer has yet to read. In that case the server first sends a PING as well, and `bodyMs` starts again with the answer.
- The server closes the connection if the socket itself takes nothing for `writeMs`. It also does so if it has to give up another response at least `writeMs` after the last one, and no body bytes went either way in between.
- Before the server closes a connection after `idleMs`, `maxRequests` or a stop, it asks with a PING whether the peer has read everything. It waits as long as the peer takes or reads some of it within each `writeMs`. Once the system of the peer has received everything, which the server can tell on Linux, the peer has to read some of it within two seconds instead. `idleMs` starts with the answer.
- Other frames, such as PING, never extend a deadline. A few bytes of credit do not either.

### TLS on the event loop

[std.http.serve_tls](serve_tls.vel) puts the same handlers behind TLS. It needs OpenSSL 3, so link with `-lssl -lcrypto`. A program that imports only `std.http.serve` does not need OpenSSL.

```vel
import std.http.serve { Handler, Server, Stop }
import std.http.serve_tls { SecureServer }
import std.tls as tls

fn serveSecurely(server: Server, handler: &mut dyn Handler, stop: &Stop) -> bool {
  var identity = match tls.Server.fromPemFiles("chain.pem", "key.pem") {
    .Ok(i) => i,
    .Err(_) => { return false },
  }
  var secure = SecureServer.new(server, identity)
  return match secure.run(handler, stop) { .Ok(_) => true, .Err(_) => false, }
}
```

- `run`, `runWorkers`, `runSockets` and `runSocketWorkers` work as in `Server`. All connections of the listener are TLS connections. For cleartext as well, bind a second `Server` and run it on its own thread.
- Clients select HTTP/2 or HTTP/1.1 through ALPN. A client without ALPN gets HTTP/1.1, and one that offers neither protocol is rejected. WebSockets run over HTTP/1.1 (`wss://`).
- `headMs` bounds the handshake and the first request together. A failed or slow handshake affects only its own connection, and the handler does not see it. A stop drops connections that are still in their handshake or have not begun it.
- Where a system cannot wait for a whole ClientHello, as on Windows, a client whose hello arrives in pieces may get HTTP/1.1.
- A finished connection ends with `close_notify`.
- A client that sends dozens of key updates without any data is disconnected.
- An idle TLS connection holds the record buffers of OpenSSL, about 35 KiB. Choose `maxConnections` so that this fits into your memory.
- An unfinished handshake holds about 70 KiB, which costs a client only a few hundred bytes. `options.maxHandshakes` bounds their number per thread, 2,048 by default. One more drops the connection whose handshake began first, unless that client has answered and only waits for the server. Honest clients finish long before that unless new handshakes arrive faster than `maxHandshakes` per round trip.

## WebSocket

### Buffered client

Use [std.http.websocket_client](websocket_client.vel) to connect a blocking client. `connect` accepts `ws://` addresses. With OpenSSL 3 and `-lssl -lcrypto`, use `std.http.https.websocket` with a `wss://` address for verified TLS. Both reject URL credentials and fragments. The timeout applies to individual connection and I/O calls. DNS is blocking.

```vel
import std.http.websocket_client as ws { Buffers, Opcode }
import std.mem.allocator { AllocRef }

fn chat(a: AllocRef) -> bool {
  var input: [4096]u8 = {}
  var output: [4096]u8 = {}
  var message: [65536]u8 = {}
  var buffers: Buffers = { input[..], output[..], message[..] }
  var protocols: [1]str = { "chat" }
  var client = match ws.connect(a, "ws://127.0.0.1:8080/chat", 5000, protocols[..], buffers) {
    .Ok(session) => session,
    .Err(_) => { return false },
  }
  match client.selected() { .Some(_) => {}, .None => { return false }, }
  match client.send(Opcode.Text, "hello", 4096) {
    .Ok(_) => {},
    .Err(_) => { return false },
  }
  while (true) {
    var event = match client.next() { .Ok(f) => f, .Err(_) => { return false }, }
    if (event.opcode == Opcode.Close) return true
    // Consume client.payload() here before calling next() again.
  }
  return false
}
```

Pass disjoint input, output and message storage for the life of the session. The last slice limits the size of a reassembled message. The HTTP upgrade response head is limited to 32 KiB. `selected()` gives the index of the selected protocol in the offered list or `None`. To skip negotiation, pass an empty slice.

`send` splits text and binary messages according to its final argument. It sends control payloads in one frame. `next()` returns complete messages and individual controls, replying automatically to Ping and Close. To close locally, call `send(Opcode.Close, "", 125)` and keep reading until Close or an error. Drop the session on error. Dropping releases the transport without sending additional frames.

`queue` frames a message like `send` but leaves it in the output buffer while it fits, so several messages share one write. `flush` sends what is queued. `next()` also sends it before it has to wait for the peer and before it returns Close. The Close of the peer is returned even if the peer no longer takes that output. `echo` queues the payload of the latest event without a copy in the caller. `stream()` gives access to the transport for its timeouts and address. Reads of a session from `connect` or `https.websocket` wait inside the kernel where that is supported, so its descriptor is then blocking.

One read can deliver many frames into the input buffer. A payload that is at least as long as the input buffer goes straight into message storage. Buffers of 4 to 16 KiB suit small messages. A larger output buffer reduces the number of writes for large client messages, which are masked in it.

### Buffered server

Use [std.http.websocket_server](websocket_server.vel) to run the same `Session` on an accepted stream. Keep one `Duplex` from the first byte, because the read that completes the request may already contain frames.

```vel
import std.http.websocket_server as ws { Duplex, Opcode }
import std.net { TcpStream }
import std.text

fn serve(stream: TcpStream) -> Result<bool, ws.WebSocketError> {
  var input: [4096]u8 = {}
  var output: [4096]u8 = {}
  var message: [65536]u8 = {}
  var scratch: [8192]u8 = {}
  var io = Duplex.new(input[..], output[..])
  {
    var request = try ws.readRequest(&mut io, &mut stream, scratch[..])
    // Check the origin, credentials and route here.
    if (!text.eq(request.target, "/chat")) return .Err(.InvalidHandshake)
      try ws.accept(&mut io, &mut stream, &request, "")
  }
  var session = ws.open(stream, io, message[..])
  while (true) {
    var event = try session.next()
    if (event.opcode == Opcode.Close) return .Ok(true)
      if (event.opcode == Opcode.Text) try session.echo(Opcode.Text, 65536)
  }
  return .Ok(false)
}
```

Set read and write timeouts on the stream before the first read. `accept` checks the request before it writes, so a caller can still send an HTTP error after `InvalidHandshake` or `Unsupported`. Its last argument names a selected protocol, usually the result of `selectProtocol`. Each session serves one connection and blocks its thread.

### Stream helpers

Use [std.http.websocket](websocket.vel) for RFC 6455 upgrades, single frames and fragmented messages. Name the local role in every call.

1. The client calls `writeClientUpgrade`, retains the key, calls `readUpgrade` with `Role.Client` and checks `verifyServerUpgrade`.
2. The server calls `readUpgrade` with `Role.Server`, checks origin, path and authorization, and calls `writeServerUpgrade`. The upgrade helper reads exactly the head. Prefer a buffered reader and continue reading from that same reader.
3. `writeFrame` generates an OS-random mask for every client frame and sends a small frame, header included, in one write. `readFrame` writes into caller storage and returns the opcode and decoded length. Consume only that prefix. Handle ping, pong and close in application code. Close the transport after any frame error or failed upgrade.

For fragmented messages use `Receiver.new(role, storage)`. Each `receiver.next(reader)` returns one complete text or binary message or a control event. Read `receiver.payload()` before the next call. A ping or pong can interrupt a fragmented message and uses separate storage. The receiver checks text after reassembly so UTF-8 scalars can cross frames. Close and all errors terminate the receiver. Supply a maximum message size via the storage slice and set a deadline for the full exchange.

`receiver.receive(&mut duplex, reader)` does the same through a persistent `std.io.buffered.Duplex`, which may read ahead into later frames. Without a blocking stream, pass the bytes that arrived to `receiver.push(bytes, &mut used)`. It performs no I/O and accepts input that is split anywhere. It returns an event and the count of bytes it consumed, or `None` when it needs the bytes that follow.

Use `writeMessage(writer, role, opcode, data, maxPayload)` to split text or binary data into frames. Each client fragment gets a fresh mask. For repeated messages keep one `Sender.new(role)` per connection. `sender.queue(&mut duplex, writer, opcode, data, maxPayload)` appends frames to the output buffer and `sender.flush` sends them. A sender draws up to 64 masks from the OS at a time and erases each one as it is used. Never share a sender between connections or between processes after a fork. Use `writeFrame` for controls. Application code manages ping replies and the close handshake. No extensions are supported.

To negotiate a subprotocol, call `writeClientUpgradeWithProtocols` and `verifyServerProtocol` with the same list. On the server, `selectProtocol(request, supported)` returns the index of the first local preference the peer offered. Pass that name to `writeServerUpgradeWithProtocol`. If the result is `None`, decline the upgrade or proceed with no selection via `writeServerUpgrade`. Protocol names are case-sensitive HTTP tokens. Offer at most 32 unique names totaling at most 4096 bytes.
