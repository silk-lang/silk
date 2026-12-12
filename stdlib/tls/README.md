# Verified TLS client

Import `std.tls` or `std.http.https` and link with OpenSSL 3 using `-lssl -lcrypto`. Specify the library search path if OpenSSL is installed outside the platform defaults. Only consumers importing these modules need those libraries. The TLS implementation is the native OpenSSL provider. Vel handles the socket, memory BIOs and certificate policy.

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

`Client.connect(stream, host)` takes ownership of an already connected `std.net.TcpStream`. Configure its read and write timeouts before moving it. Each timeout applies to an individual TCP operation. Set an overall deadline separately if needed.

The client requires TLS 1.2 or newer and verifies the certificate chain with the OpenSSL default trust paths. Check the system root configuration when deploying. OpenSSL also reads its normal trust environment, including `SSL_CERT_FILE` and `SSL_CERT_DIR`. DNS names use SNI and a DNS subject alternative name. Numeric addresses match IP subject alternative names. No insecure verification mode is available.

Use the standard Reader and Writer interfaces or call `read` and `write` directly. A zero-byte read for a nonempty buffer requires peer close notification. Drop releases the stream even if the handshake fails. Call `shutdown` explicitly to send a close notification. Discard a failed stream, including on timeout.

This synchronous client supports HTTP/1.x and other byte-stream protocols. It provides no TLS server, ALPN, mutual authentication, revocation checking or certificate pinning. The Vel binding has not undergone independent security review.
