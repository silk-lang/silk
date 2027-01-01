# std.msgpack

Choose the smallest interface needed for a MessagePack payload.

- `validate(bytes)` checks that the slice contains exactly one complete value.
- `Scanner.new(bytes)` borrows the input. `next()` reads one scalar or
  container header. After an array header, read `count` values. After a map
  header, read `count` alternating key and value pairs. `readValue()` consumes a
  complete subtree and returns its encoded bytes. A failed operation leaves
  the cursor at the start of that token or value. Check `pos` against the input
  length to distinguish exhaustion from a truncated payload.
- `MsgpackDoc.parse(alloc, bytes)` owns the original bytes and builds an index.
  Use `root`, `arrayGet`, `get`, `mapEntry`, `token` and `encoded`. A named
  lookup selects the first matching string key. `arrayGet` and `mapEntry` count
  from the start each time: walk a long container with `next(container, id)`. Map iteration preserves
  duplicate and non-string keys. Tokens and encoded slices borrow the document.
- The streaming writers append to a `ByteBuf`. Supply the count to `writeArray`
  or `writeMap` and write that many items or pairs. Callers track counts. Do
  not use input that aliases the output buffer.

The reader handles all standard markers except reserved 0xc1. String payloads
must be UTF-8. Binary data and extension payloads are opaque, including
timestamps. Integers up to the signed 64-bit maximum use `Kind.Integer` and `intVal`.
Larger values use `Kind.Unsigned` and `uintVal`. Both floating-point formats
read into `floatVal` as f64. Full-value operations cap nesting at 128 containers.
The token scanner has no depth limit and does not check container counts.

## Typed records

```silk
import std.schema.msgpack as codec
import std.collections.bytes { ByteBuf }
import std.mem.allocator { AllocRef }

struct Point { pub x: i32, pub y: i32 }

fn roundTrip(a: AllocRef) -> Result<bool, codec.CodecError> {
  var buf = ByteBuf.new(a)
  var p: Point = { -9, 8 }
  try codec.encodeToBuf(&p, &mut buf)
  var q: Point = {}
  try codec.decode(buf.asStr(), &mut q)
  return .Ok(q.x == p.x && q.y == p.y)
}
```

Use copyable records with booleans, integers through 64 bits, f32/f64, strings,
fixed arrays, options and enums. Fields are encoded in declaration order. The
decoder accepts reordering and rejects unknown or duplicate fields, absent
non-optionals, integer overflow and trailing data. Missing optional fields
become `.None`. A nil represents `.None`, so avoid nested options. Strings
borrow the input. The output value remains unchanged on failure.

`encodeWithSchemaToBuf` and `decodeWithSchema` additionally apply
`std.schema` aliases and validation at the root. Give fields distinct wire
names. Use the dynamic or streaming API for extensions and binary payloads.
