# Binary and text formats

Inputs are borrowed. Use a separate output buffer. The encoders and decoders write the reported prefix and preserve the rest. On validation or capacity errors they leave the buffer unchanged.

| Module | Operations |
|---|---|
| `std.encoding.endian` | Read and write integers in little and big endian order |
| `std.encoding.hex` | `encode(input, out)` writes lowercase hexadecimal. `decode(input, out)` accepts either case |
| `std.encoding.base64` | `encode(input, out, encoding)` and `decode(input, out, encoding)`. Size with `encodedLength(n, encoding)` or `decodedLength(input, encoding)` |
| `std.encoding.pem` | `encode(label, bytes, out)` wraps Base64 at 64 characters. `find(text, offset)` returns a borrowed section |
| `std.encoding.uuid` | `Uuid.parse`, `parseUrn`, `formatInto`, `formatUrnInto` and constructors v1 through v8 in network byte order |
| `std.encoding.protobuf` | Read and append individual protobuf wire fields, including opaque embedded messages |

## Protocol buffers

Call `protobuf.read(input, &mut offset)` while `offset < input.len`. Field data borrows the input and may contain arbitrary bytes. Varints and fixed-width values appear in `bits`. Interpret the field according to your schema, including signed values, ZigZag, packed repeated fields and UTF-8 validation. Deprecated groups are unsupported. Apply your own recursion limit to nested messages.

Use `number`, `fixed64`, `bytes` or `append` to write a field. A failed append restores the length and a failed read leaves the offset unchanged. The [Perfetto exporter](../trace/perfetto.silk) uses this API for nested packets.

## Base64 and PEM

Base64 uses RFC 4648. Choose `.Standard` or `.Url` for padded data, `.RawStandard` or `.RawUrl` for unpadded data. Decoding rejects whitespace, misplaced padding, nonzero unused bits and mixed alphabets.

PEM accepts space, tab, CR and LF within the payload. Pass `section.nextPos` as the next offset to walk concatenated blocks. Check `section.label` against the expected type, call `section.decodedLength()` for the required size, then `section.decode(out)`. Legacy encrypted PEM headers are unsupported. DER parsing, key validation and certificate verification belong to the consumer.

## UUIDs

Use `Uuid.v4()` for OS-generated random IDs. Use `Uuid.v7(unixMilliseconds)` for time-ordered IDs. Same-millisecond v7 IDs have random order. Both operations propagate randomness failures. Their `FromRandom` variants accept caller-supplied bytes and require fresh secure randomness. Formatting needs 36 bytes for canonical text and 45 for a URN. Parsing preserves even unknown version and variant bits.

Versions 1 and 6 require Gregorian 100 ns ticks, a 14-bit sequence and a 6-byte node. Version 2 uses the legacy DCE layout. Callers must prevent repeated combinations. Versions 3 and 5 hash the exact name bytes with MD5 and SHA-1 respectively. Use UUIDs as identifiers only.

[Original Silk encoding reference](https://github.com/silk-lang/silk/tree/2a50c925b/stdlib/silk/encoding) · [MIT license](../crypto/LICENSE-silk)
