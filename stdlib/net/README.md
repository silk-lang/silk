# Internet sockets

Import `std.net` for `IpAddress`, `Endpoint`, `resolve`, `TcpListener`, `TcpStream`, `UdpSocket` and `NetError`. [Unix domain streams](unix.silk) have their own namespace. [Address parsing and formatting](address.silk) work without OS calls or allocation.

```silk
import std.net { Endpoint, TcpListener, TcpStream, NetError }

fn roundTrip() -> Result<bool, NetError> {
  var listener = try TcpListener.bind(Endpoint.loopback(0), 8)
  var endpoint = try listener.localAddress()
  var sender = try TcpStream.connectTimeoutMs(endpoint, 2000)
  var peer = try listener.accept()
  sender.setWriteTimeoutMs(2000)
  peer.setReadTimeoutMs(2000)
  try sender.writeAll("hi")
  var buf: [2]u8 = {}
  try peer.readExact(buf[..])
  return .Ok(buf[0] == 'h' && buf[1] == 'i')
}
```

- Use `Endpoint.parse("127.0.0.1:8080")` or `Endpoint.parse("[::1]:8080")` for numeric endpoints. Use bare literals with `IpAddress.parse`. Numeric addresses reject short IPv4, leading zeros and zone suffixes. IPv6 scope IDs can be set on an endpoint manually. Formatting a scoped endpoint returns an error. Ports are host-order `u16` values. Binding port 0 lets the kernel choose.
- `resolve(host, port, endpoints[..])` returns the number of unique entries written, up to the supplied capacity. IP literals bypass DNS. Names use blocking system resolution in host preference order. Supply ASCII DNS names without a trailing dot. International domain names need prior IDNA conversion.
- `resolveWithHints(host, port, hints, endpoints[..])` also accepts a `ResolveHints` value. Select `.family=.IPv4` or `.family=.IPv6` to restrict the result. For IPv6, `.v4Mapped=true` permits IPv4-mapped addresses when IPv6 records are unavailable. Set `.all=true` as well to include both. `.addrConfig=true` limits name lookups to families configured on the local host. Literal IPs bypass the system resolver, honoring family and mapping choices.
- Use `TcpListener.bindReusable(endpoint, backlog)` on each startup to enable `SO_REUSEADDR` before binding. It allows restarting on the same port while prior connections remain in `TIME_WAIT`. Ordinary `bind` keeps the system defaults. `TcpListener.bindShared(endpoint, backlog)` enables `SO_REUSEPORT` so several listeners of one user can share a port. Linux spreads incoming connections over them. macOS allows the shared port without balancing it, and Windows returns `BindFailed`.
- Handles close on drop. Explicit `close()` is idempotent. `fd()` borrows the underlying descriptor, which is nonblocking unless `useKernelTimeouts` returned true. Leave ownership and flags unchanged. `TcpStream` also implements `std.io.reader.Reader` and `std.io.writer.Writer`. A successful zero-byte read into a nonempty buffer means end of stream. `shutdownWrite` keeps the read half open.
- Connected and accepted TCP streams set `TCP_NODELAY`, so small writes leave at once. Gather related pieces into one write. `setNoDelay(false)` restores the coalescing of the kernel.
- `writeVectored(parts)` sends a prefix of the concatenated byte slices in one system call and returns its length. `writeAllVectored(parts)` sends all of them in order. `writeAllMore(data)` marks data that another write follows at once, which lets Linux fill packets across the two.
- These synchronous operations poll on the calling thread. Negative timeouts wait indefinitely, zero polls, and positive values set a millisecond wait budget. The budget covers one whole operation, including `readExact` and `writeAll`, and starts when the operation first waits. `readBudget()` and `readPart(buf, &mut budget)` spread one budget over several reads. A timeout after partial transfer can leave a prefix read or written. A read that follows one of 16 KiB or more may check the socket for up to about 4 microseconds before it sleeps. That saves wakeups when the sender runs on another core of the same machine. A stream whose checks find nothing makes them ever more rarely, down to once in 256 sleeps. `acceptTimeoutMs` returns `Ok(None)` on timeout.
- An event loop uses the calls that never wait and ignore the timeouts. `TcpStream.startConnect(endpoint)` begins a connection. Once the descriptor is writable, `finishConnect()` returns true, or false if the attempt is still in progress. `tryRead` and `tryWrite` return `None` when the caller has to wait for readiness first. `acceptTimeoutMs(0)` accepts one waiting connection.
- `TcpStream.useKernelTimeouts()` lets a read wait inside one `recv` call instead of polling first. It clears `O_NONBLOCK`, so use it only for a stream that no event loop or duplicated descriptor shares. Timeouts keep their meaning. Changing the read timeout costs one extra system call on the next read. The method returns false and changes nothing outside Linux.
- `TcpStream.wakeFor(count)` lets the reads of a stream with kernel timeouts sleep until `count` bytes have arrived, instead of waking up for each packet of a large transfer. A read sleeps like that for at most a tenth of a second. Then it takes what is there, or waits for the next byte until its timeout. The end of the stream wakes it at once. Go back to `wakeFor(1)` while twice the count is still to come, else a read may sleep for bytes that nobody sends. A function in the field `pace` is called before each read with room for more than 256 KiB, so that it can choose the count. A count near the size of the receive window stops the sender: [`std.http.download`](../http) shows how to choose one. On other systems the call changes nothing.
- UDP preserves zero-length datagrams. `receiveFrom` returns the source endpoint and length. A short buffer consumes the datagram and returns `Truncated`. Discard that buffer's contents.
- The socket and resolver bindings target 64-bit Linux and macOS. Tests use loopback and local name resolution.
