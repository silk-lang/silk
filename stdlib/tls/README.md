# TLS streams

Import `std.tls` or `std.http.https` and link OpenSSL 3 using `-lssl -lcrypto`. Supply a library search path if OpenSSL is outside the platform defaults. Only consumers importing these modules need those libraries. OpenSSL handles TLS. Vel handles the socket, memory BIOs and certificate policy.

Each handshake takes ownership of a connected `std.net.TcpStream`. Configure its read and write timeouts before moving it. A timeout applies to an individual TCP operation. Set an overall deadline separately if needed. Both endpoints require TLS 1.2 or newer and disable renegotiation.

## Client

For a single HTTPS request, use the verified HTTP/1.x client.

```vel
import std.http.https
import std.http { HttpError }
import std.mem.allocator { AllocRef }

fn status(a: AllocRef, address: str) -> Result<u16, HttpError> {
  response := try https.get(a, address);
  head := try response.head();
  return .Ok(head.status);
}
```

For a byte stream, call `Client.connect(socket, host)`. The client verifies the certificate chain against the OpenSSL default trust paths, including the normal `SSL_CERT_FILE` and `SSL_CERT_DIR` environment variables. Verify the deployed trust store. ASCII DNS names use SNI and a DNS subject alternative name. Bare numeric addresses require an IP subject alternative name. The client always verifies the peer.

## Server

Create a server once with `Server.fromPemFiles(chainPath, keyPath)`. The certificate PEM must begin with the leaf, followed by any intermediates. Supply the matching unencrypted PEM private key in a protected file. Encrypted keys fail without prompting. File paths must be 1–4095 bytes and contain no NUL bytes. Recreate the server to load rotated files. Each stream retains the native context independently.

Call `server.accept(socket)` for an ordinary TLS handshake. To require a specific application protocol, call `acceptWithAlpn`. This example accepts one connection and sends a greeting to clients that offer the custom protocol.

```vel
import std.net { TcpListener, Endpoint }
import std.tls { Server }
import std.io.writer

fn main() -> i32 {
  server := match Server.fromPemFiles("cert.pem", "key.pem") {
    .Ok(s) => s, .Err(_) => { return 1; },
  };
  listener := match TcpListener.bind(Endpoint.loopback(8443), 8) {
    .Ok(l) => l, .Err(_) => { return 2; },
  };
  socket := match listener.accept() {
    .Ok(t) => t, .Err(_) => { return 3; },
  };
  socket.setReadTimeoutMs(5000);
  socket.setWriteTimeoutMs(5000);
  protocols: [1]str = { "greeting/1" };
  stream := match server.acceptWithAlpn(socket, protocols[..]) {
    .Ok(s) => s, .Err(_) => { return 4; },
  };
  match writer.writeAll(&mut stream, "hello\n") {
    .Ok(_) => {}, .Err(_) => { return 5; },
  };
  return match stream.shutdown() { .Ok(_) => 0, .Err(_) => 6, };
}
```

With a local `localhost` certificate trusted by `ca.pem`, try the server from another terminal.

```sh
openssl s_client -connect 127.0.0.1:8443 -servername localhost -verify_hostname localhost -verify_return_error -CAfile ca.pem -alpn greeting/1 -quiet
```

## Protocol negotiation

`Client.connectWithAlpn(socket, host, protocols)` and `server.acceptWithAlpn(socket, protocols)` accept a slice of opaque protocol names. An empty slice disables ALPN. Each name is 1–255 bytes. The encoded list, including one length byte per name, may occupy up to 1024 bytes. Invalid local lists return `InvalidProtocol`.

With a nonempty list, both endpoints require a selection. The server chooses its first supported protocol present in the client's offer. Disjoint offers fail the handshake. A peer that omits ALPN can finish the TLS handshake, but the requiring endpoint then closes the connection with `MissingProtocol` before returning a stream. Check `stream.negotiatedProtocol()` before dispatching among several application protocols. The selected identifier borrows the stream.

## Mutual authentication and dedicated trust roots

`Server.withClientAuth(chainPath, keyPath, clientCaPath)` requires a valid client certificate on every connection. Use a dedicated CA bundle for allowed clients. Server sessions are never resumed. The ordinary server constructor authenticates only the server.

```vel
import std.net { TcpStream }
import std.tls { Client, ClientOptions, PemFiles, Stream, TlsError }

fn connect(socket: TcpStream, host: str) -> Result<Stream, TlsError> {
  identity: PemFiles = { "client-chain.pem", "client-key.pem" };
  options := ClientOptions.defaults();
  options.identity = .Some(identity);
  options.caFile = .Some("server-ca.pem");
  protocols: [1]str = { "greeting/1" };
  return Client.connectWithOptions(socket, host, protocols[..], &options);
}
```

A custom CA file replaces the default trust sources for this connection. Leave either option at its default to use system trust or omit a client identity. With TLS 1.3 a client may learn of a rejected identity on its first I/O operation.

Chain validation authenticates certificates. Applications still decide which identities may perform each operation. `stream.peerSha256(&mut digest)` writes a SHA-256 fingerprint of the peer's DER leaf certificate into a `[32]u8` on `Ok(true)`. An ordinary server without client authentication receives `Ok(false)`. Only use the buffer on `Ok(true)`.

## I/O and limits

`Stream` names the same owned stream type as `Client`. Use the standard Reader and Writer interfaces or call `read` and `write` directly. Handle short transfers. A zero-byte read for a nonempty buffer requires peer close notification. Call `shutdown` to send a close notification. Drop releases the underlying socket without blocking, even on handshake failure. Discard a failed stream, including on timeout.

The synchronous binding currently has one identity per server context and no revocation checking or automatic certificate rotation. It has not undergone independent security review.
