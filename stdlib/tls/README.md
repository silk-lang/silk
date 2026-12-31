# TLS streams

Import `std.tls` for clients, which `std.http.https` does too, and link the libcrypto of OpenSSL 3 with `-lcrypto`. Import `std.tls.server` for servers and link `-lssl -lcrypto`. Supply a library search path if OpenSSL is outside the platform defaults. Only programs that import these modules need the libraries.

The client speaks TLS itself. libcrypto supplies the ciphers, hashes, key exchange, signatures and the checks of certificate chains. The server leaves the protocol to libssl.

Each handshake takes ownership of a connected `std.net.TcpStream`. Configure its read and write timeouts before moving it, or later with the methods of the same names. A timeout applies to each read from or write to the socket, so a slow transfer goes on while bytes arrive in time. Records without data cannot prolong a call without end. Once one `read` has taken as much as a whole record, a single read timeout covers the rest of the call. In a handshake that happens after 128 KiB. Set an overall deadline separately if needed. A socket switched with `useKernelTimeouts` keeps that mode under TLS. Both ends require TLS 1.2 or newer and refuse renegotiation.

## Client

For a single HTTPS request, use the verified HTTP/1.x client.

```silk
import std.http.https
import std.http { HttpError }
import std.mem.allocator { AllocRef }

fn status(a: AllocRef, address: str) -> Result<u16, HttpError> {
  var response = try https.get(a, address)
  var head = try response.head()
  return .Ok(head.status)
}
```

For a byte stream, call `Client.connect(socket, host)`. The client verifies the certificate chain against the OpenSSL default trust paths, including the normal `SSL_CERT_FILE` and `SSL_CERT_DIR` environment variables. Verify the deployed trust store. ASCII DNS names use SNI and a DNS subject alternative name. Bare numeric addresses require an IP subject alternative name. The client always verifies the peer.

### What the client offers

- TLS 1.3 and TLS 1.2 with AES-128-GCM, AES-256-GCM and ChaCha20-Poly1305.
- Key exchange over X25519, P-256 and P-384. The first message has a key for X25519, so a server that wants another group costs a round trip in TLS 1.3. Every connection has a key of its own.
- Certificates with RSA, RSA-PSS, ECDSA and Ed25519 keys. RSA keys need 2048 bits and signatures SHA-256 or better. The leaf must be allowed to sign. In TLS 1.2 a server whose ECDSA key is not on one of the three curves above can refuse the connection.
- In TLS 1.2 only forward secrecy and authenticated encryption, no compression, and only servers with the extended master secret and secure renegotiation.
- Resumption in TLS 1.3 always with a new key exchange, and no early data. The client answers key updates and changes its own key in time.
- TLS 1.2 cannot change keys, and the client does not end a connection because of its age. RFC 9325, section 4.4 recommends at most 2^24.5 records under one key of AES-GCM, which is about 380 GB of data in full records. Open a new connection earlier if one would transfer more.

There is no fallback to other versions, suites or implementations. It has no hybrid post-quantum groups, encrypted ClientHello or certificate compression.

The last message of the client handshake leaves together with the first data. If the client has nothing to say first, its next `read`, `tryRead`, `advance`, `silent` or `shutdown` sends it. Do not let a new connection rest without one of them, or the server waits for the end of the handshake.

### Contexts, chains and sessions kept between connections

Reading a CA bundle costs far more than a handshake, so the process keeps up to 16 client contexts. A context serves only connections with the same CA file or default trust paths, the same `SSL_CERT_FILE` and `SSL_CERT_DIR` values, and the same client identity paths. Each connection checks the device, inode, size, mode and timestamps of those files and directories before reuse. Any difference reloads everything. Files changed within the last two seconds are always read again. No context serves new connections for longer than five minutes after loading, which bounds changes that metadata does not show, such as editing a certificate in place inside a CA directory.

Clients resume earlier sessions with servers that offer them, which skips the certificate exchange. A session is reused only under the same context, host, port and protocol list, and only while every certificate of the original chain is in force. TLS 1.3 tickets are used once. `stream.resumed()` reports resumption, and `peerSha256` still returns the original certificate.

In a full handshake a server usually presents the certificates that it presented before. If all of them are the same byte for byte, under the same context, host, port and protocol list, the client does not parse them and check the chain again. It compares their SHA-256 and checks that every certificate of the chain it built is still in force. The signature over the handshake, which proves that the server holds the key, is checked in every full handshake.

Neither sessions nor chains outlive their context, so the full chain is verified at least every five minutes for each peer. Set `ClientOptions.fullHandshake` to use and keep neither: the certificates are then verified from scratch, and two connections cannot be linked by a session.

Cached contexts hold client private keys in memory. Each new client connection, whatever its configuration, releases all contexts older than five minutes. Nothing does so in the background, so a process that opens no further TLS connections keeps its contexts and keys. Call `clearClientCache()` to release them and all sessions at once, for example after the last connection or before dropping privileges. Open streams keep working.

## Server

Create a server once with `Server.fromPemFiles(chainPath, keyPath)`. The certificate PEM must begin with the leaf, followed by any intermediates. Supply the matching unencrypted PEM private key in a protected file. Encrypted keys fail without prompting. File paths must be 1–4095 bytes and contain no NUL bytes. Recreate the server to load rotated files. Each stream retains the native context independently. Threads may share one server.

A server performs a full handshake on every connection unless `server.allowResumption()` is called before the first accept. It then issues tickets to clients, encrypted with a random key that lives as long as the server value. Recreate the server regularly to replace that key, since TLS 1.2 sessions resumed with it have no forward secrecy. The method returns false for a server that authenticates clients.

Call `server.accept(socket)` for an ordinary TLS handshake. To require a specific application protocol, call `acceptWithAlpn`. This example accepts one connection and sends a greeting to clients that offer the custom protocol.

```silk
import std.net { TcpListener, Endpoint }
import std.tls.server { Server }
import std.io.writer

fn main() -> i32 {
  var server = match Server.fromPemFiles("cert.pem", "key.pem") {
    .Ok(s) => s, .Err(_) => { return 1 },
  }
  var listener = match TcpListener.bind(Endpoint.loopback(8443), 8) {
    .Ok(l) => l, .Err(_) => { return 2 },
  }
  var socket = match listener.accept() {
    .Ok(t) => t, .Err(_) => { return 3 },
  }
  socket.setReadTimeoutMs(5000)
  socket.setWriteTimeoutMs(5000)
  var protocols: [1]str = { "greeting/1" }
  var stream = match server.acceptWithAlpn(socket, protocols[..]) {
    .Ok(s) => s, .Err(_) => { return 4 },
  }
  match writer.writeAll(&mut stream, "hello\n") {
    .Ok(_) => {}, .Err(_) => { return 5 },
  }
  return match stream.shutdown() { .Ok(_) => 0, .Err(_) => 6, }
}
```

With a local `localhost` certificate trusted by `ca.pem`, try the server from another terminal.

```sh
openssl s_client -connect 127.0.0.1:8443 -servername localhost -verify_hostname localhost -verify_return_error -CAfile ca.pem -alpn greeting/1 -quiet
```

## Event loops

`Client.begin(socket, host)` and `server.begin(socket)` prepare a stream without socket I/O. `Client.beginWithOptions` and `server.beginWithAlpn` take the same arguments as their blocking counterparts and apply the same checks. The TCP connection must be established. A client may read its trust files at this point.

Drive the stream with `advance`, `tryRead`, `tryWrite`, `tryWriteVectored` and `tryShutdown`. They never wait and ignore the socket timeouts. Each reports `WantsRead` or `WantsWrite` when the loop has to wait until the descriptor `stream.socket().fd()` is ready. The loop also enforces deadlines, by dropping the stream.

```silk
import std.tls { Client, Transfer, TlsError }

// Returns what to wait for before the next call, or Closed.
fn drain(stream: &mut Client, take: fn(&[u8])) -> Result<Transfer, TlsError> {
  var buf: [16384]u8 = {}
  while (true) {
    var outcome = try stream.tryRead(buf[..])
    match outcome {
      .Done(n) => take(buf[..n]),
      _ => { return .Ok(outcome) },
    }
  }
}
```

- `advance` returns `Done` once the handshake and all verification are complete. Until then `negotiatedProtocol` returns `None` and `peerSha256` an error. Transfers complete the handshake first, so calling `advance` is only necessary to learn the protocol before them, or to send the last message of a client that has no data yet.
- One readiness event can deliver several records. Read until `WantsRead`. After the handshake one call takes a bounded amount from the socket, so a flood of records without data cannot keep it busy. `WantsRead` can therefore leave input in the socket. Use level-triggered readiness, or call again while `flowing()` is true, since an edge-triggered event would not come again. If `tryRead` returns `WantsWrite`, wait for writability alone until the next `tryRead`, since the input left in the socket would end every other wait at once. To stop earlier, check `buffered()`, which is true while input that was taken from the socket is still unread. `flowing()` is true if the last call may have left input in the socket, as in the middle of an upload, so that another call is worthwhile. If it is false, that call has found the socket empty. `pending()` counts the bytes that are already decrypted.
- A client ends the connection after about 40 messages without data in a row, such as key updates, session tickets and empty records. For servers, `updates()` counts the messages without data since `tryRead` last returned data. Honest peers send few. End the connection if there are many, because each costs the receiver more than the sender.
- `tryWrite` returns `Done(n)` for the bytes that have left the stream. The next write must continue with the bytes after them and may add more. They can come from another address, but must not change, since the stream may already have encrypted the next 80 KiB and sent a part of them. It keeps the rest, so reading can go on while a write is blocked, also when the peer changes its keys. `tryShutdown` returns `Truncated` until such a write is complete.
- `Closed` means that the peer sent close notification. The end of the TCP stream without it is the error `Truncated`. Every error is final.

Blocking calls work on the same stream and wait for the socket as usual.

## Protocol negotiation

`Client.connectWithAlpn(socket, host, protocols)` and `server.acceptWithAlpn(socket, protocols)` accept a slice of opaque protocol names. An empty slice disables ALPN. Each name is 1–255 bytes. The encoded list, including one length byte per name, may occupy up to 1024 bytes. Invalid local lists return `InvalidProtocol`.

With a nonempty list, both endpoints require a selection. The server chooses its first supported protocol present in the client's offer. Disjoint offers fail the handshake. A peer that omits ALPN can finish the TLS handshake, but the requiring endpoint then closes the connection with `MissingProtocol` before returning a stream. Check `stream.negotiatedProtocol()` before dispatching among several application protocols. The selected identifier borrows the stream.

## Mutual authentication and dedicated trust roots

`Server.withClientAuth(chainPath, keyPath, clientCaPath)` requires a valid client certificate on every connection. Use a dedicated CA bundle for allowed clients. Sessions of such a server are never resumed. The ordinary server constructor authenticates only the server.

```silk
import std.net { TcpStream }
import std.tls { Client, ClientOptions, PemFiles, TlsError }

fn connect(socket: TcpStream, host: str) -> Result<Client, TlsError> {
  var identity: PemFiles = { "client-chain.pem", "client-key.pem" }
  var options = ClientOptions.defaults()
  options.identity = .Some(identity)
  options.caFile = .Some("server-ca.pem")
  var protocols: [1]str = { "greeting/1" }
  return Client.connectWithOptions(socket, host, protocols[..], &options)
}
```

A custom CA file replaces the default trust sources for this connection. Leave either option at its default to use system trust or omit a client identity. The chain file holds the leaf and all intermediates that the server needs, and the client sends exactly these. If the server accepts no signature that the key can make, the client sends no certificate and leaves the decision to the server. With TLS 1.3 a client may learn of a rejected identity on its first I/O operation.

Chain validation authenticates certificates. Applications still decide which identities may perform each operation. `stream.peerSha256(&mut digest)` writes a SHA-256 fingerprint of the peer's DER leaf certificate into a `[32]u8` on `Ok(true)`. An ordinary server without client authentication receives `Ok(false)`. Only use the buffer on `Ok(true)`.

## I/O and limits

`Client` and `std.tls.server.Stream` have the same methods for data. Use the standard Reader and Writer interfaces or call `read` and `write` directly. Handle short transfers. One `write` accepts at most 1 MiB and returns once all accepted bytes have been passed to the socket. Each `write` produces at least one record, so gather small pieces first. A zero-byte read for a nonempty buffer requires peer close notification. Call `shutdown` to send a close notification. Drop releases the underlying socket without blocking, even on handshake failure. Discard a failed stream, including on timeout. After an error the buffer of a `read` can hold bytes that nobody has authenticated.

Check a connection that has been idle with `silent()` before you send a new request on it. It never waits. It returns false if data, close notification, the end of the TCP stream or a failure has arrived, or more input than one call takes from the socket. Session tickets do not count and are kept for later connections. Data that it finds can still be read.

There is one identity per server or client context, no revocation checking and no automatic certificate rotation. Neither end has undergone independent security review.
