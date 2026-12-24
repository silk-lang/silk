# Buffered streams

Use [`std.io.buffered.Duplex`](buffered.silk) to keep read-ahead and pending writes across protocol operations on the same stream. The caller provides disjoint input and output slices. A zero-length buffer passes that direction through directly. The stream and buffers remain caller-owned.

```silk
import std.io.buffered { Duplex }
import std.io.reader
import std.io.writer
import std.io.error { IoError }
import std.net { TcpStream }

fn exchange(stream: &mut TcpStream, result: &mut [u8]) -> Result<bool, IoError> {
  var input: [4096]u8 = {}
  var output: [512]u8 = {}
  var io = Duplex.new(input[..], output[..])
  {
    var w = io.writer(stream)
    try writer.writeAll(&mut w, "ping\n")
    try w.flush()
  }
  var r = io.reader(stream)
  return reader.readExact(&mut r, result)
}
```

- Each adapter borrows the stream and both buffers temporarily. Switch directions by ending the scope. For direct access use `io.read(stream, dst)`, `io.write(stream, src)` and `io.flush(stream)`.
- `fill(stream)` refills empty read-ahead with one read. `peek()` returns the unread bytes and `skip(count)` consumes them. For output, write into a prefix of `room()` and call `commit(count)`. `drain(stream)` writes pending output without flushing the stream.
- Flush before waiting for a reply. Drop performs no I/O. Retain the same `Duplex` while `available()` reports unread bytes or `pending()` reports buffered output.
- EOF leaves the write side usable. On a transport error the original failure is returned once and the session becomes terminal. Later operations fail with `BrokenPipe`, preventing an accidental replay of a partially written buffer.
- `buffered.transfer(reader, writer, scratch, limit)` copies up to a byte limit using caller storage and returns the transferred count. A short count indicates EOF. Supply nonempty scratch space for a positive limit. Flush the destination explicitly.

## Single-byte reads

[`BufferedReader.readByte()`](reader.silk) returns `.Ok(.Some(byte))` for a byte and `.Ok(.None)` at EOF. Handle `.Err` separately from EOF.
