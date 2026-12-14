# Internet sockets

Import `std.net` for `IpAddress`, `Endpoint`, `resolve`, `TcpListener`, `TcpStream`, `UdpSocket` and `NetError`. [Unix domain streams](unix.vel) have their own namespace. [Address parsing and formatting](address.vel) work without OS calls or allocation.

```vel
import std.net { Endpoint, TcpListener, TcpStream, NetError }

fn roundTrip() -> Result<bool, NetError> {
  listener := try TcpListener.bind(Endpoint.loopback(0), 8);
  endpoint := try listener.localAddress();
  sender := try TcpStream.connectTimeoutMs(endpoint, 2000);
  peer := try listener.accept();
  sender.setWriteTimeoutMs(2000);
  peer.setReadTimeoutMs(2000);
  try sender.writeAll("hi");
  buf: [2]u8 = {};
  try peer.readExact(buf[..]);
  return .Ok(buf[0] == 'h' && buf[1] == 'i');
}
```

- Use `Endpoint.parse("127.0.0.1:8080")` or `Endpoint.parse("[::1]:8080")` for numeric endpoints. Use bare literals with `IpAddress.parse`. Numeric addresses reject short IPv4, leading zeros and zone suffixes. IPv6 scope IDs can be set on an endpoint manually. Formatting a scoped endpoint returns an error. Ports are host-order `u16` values. Binding port 0 lets the kernel choose.
- `resolve(host, port, endpoints[..])` returns the number of unique entries written, up to the supplied capacity. IP literals bypass DNS. Names use blocking system resolution in host preference order. Supply ASCII DNS names without a trailing dot. International domain names need prior IDNA conversion.
- `resolveWithHints(host, port, hints, endpoints[..])` also accepts a `ResolveHints` value. Select `.family=.IPv4` or `.family=.IPv6` to restrict the result. For IPv6, `.v4Mapped=true` permits IPv4-mapped addresses when IPv6 records are unavailable. Set `.all=true` as well to include both. `.addrConfig=true` limits name lookups to families configured on the local host. Literal IPs bypass the system resolver, honoring family and mapping choices.
- Use `TcpListener.bindReusable(endpoint, backlog)` on each startup to enable `SO_REUSEADDR` before binding. It allows restarting on the same port while prior connections remain in `TIME_WAIT`. Ordinary `bind` keeps the system defaults.
- Handles close on drop. Explicit `close()` is idempotent. `fd()` borrows the underlying nonblocking descriptor. Leave ownership and flags unchanged. `TcpStream` also implements `std.io.reader.Reader` and `std.io.writer.Writer`. A successful zero-byte read into a nonempty buffer means end of stream. `shutdownWrite` keeps the read half open.
- These synchronous operations poll on the calling thread. Negative timeouts wait indefinitely, zero polls, and positive values set a millisecond wait budget. A timeout after partial transfer can leave a prefix read or written. `acceptTimeoutMs` returns `Ok(None)` on timeout.
- UDP preserves zero-length datagrams. `receiveFrom` returns the source endpoint and length. A short buffer consumes the datagram and returns `Truncated`. Discard that buffer's contents.
- The socket and resolver bindings target 64-bit Linux and macOS. Tests use loopback and local name resolution.
