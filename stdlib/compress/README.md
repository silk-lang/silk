# std.compress

Bounded complete-buffer compression and archive codecs in Silk. Adapted from [the original Silk compression library](https://github.com/silk-lang/silk/tree/2a50c925bba091f44bf96cb1e5de2d59ac27ce38/stdlib/silk/compress) under its [MIT license](LICENSE).

```silk
import std.compress

fn main() -> i32 {
  var raw: [7]u8 = { 1, 2, 0, 253, 255, 104, 105 }
  var out: [2]u8 = {}
  var n = match compress.inflateRaw(raw[..], out[..]) {
    .Some(count) => count,
    .None => { return 1 },
  }
  return n == 2 && out[0] == 'h' && out[1] == 'i' ? 0 : 2
}
```

All codecs accept disjoint input and output slices. The output also provides the history window. On success use the returned prefix length. The existing inflate functions return `.None` on failure. Other codecs return a typed `Result`. Discard partial output on error. Choose a maximum output size before calling. The caller owns all buffers.

- `inflateRaw` accepts a single DEFLATE stream with stored, fixed or dynamic blocks.
- `inflateZlib` checks the header, window and Adler-32. Preset dictionaries are unsupported. Use `inflateZlibMember(input, output, &mut consumed)` to read one zlib stream from a larger buffer. It accepts trailing bytes and sets `consumed` to the complete stream length only on success.
- `inflateGzip` accepts consecutive members and checks optional header CRCs, member sizes and CRC-32. Each member starts with a fresh history. Zero bytes behind a member are padding, as on tapes.
- `crc32` and `adler32` return checksums for one slice. To process multiple slices, pass the previous result to `crc32Update` or `adler32Update`. Start with 0 for CRC-32 and 1 for Adler-32.

- `deflateRaw`, `deflateZlib`, and `deflateGzip` write deterministic streams using fixed Huffman codes and greedy LZ77 matching, with stored blocks for incompressible data. Allow five bytes per 65,535 input bytes rounded up, at least two bytes for an empty stream, plus six bytes for zlib or eighteen for gzip.

## Additional codecs

Import only the codecs needed. These implementations require no external libraries. The caller supplies the input and output buffers. The archive and DEFLATE routines, XZ, LZMA and Zstandard need no heap allocation.

| Import | Operations and limits |
|---|---|
| `std.compress.brotli` | `decode(allocator, input, output)` consumes one RFC 7932 stream, including metadata, context maps, [dictionary and word transforms](LICENSE-brotli). The `AllocRef` supplies one temporary workspace of about 1.1 MiB, freed before return. `encode(input, output)` writes a 22-bit-window stream with stored or uniform-run blocks. |
| `std.compress.lzma` | `decode(input, output)` for LZMA-alone and `decode2(input, output, dictionaryBytes)` for raw LZMA2. Uses a fixed probability table for lc + lp up to 4. Adapted from the original Silk library and [Zig](LICENSE-zig). |
| `std.compress.xz` | `decode(input, output)` supports multiple streams and blocks with one LZMA2 filter. Validates the index, header, footer and block integrity checks (none, CRC-32, CRC-64 or SHA-256). |
| `std.compress.zstd` | `decode(input, output)` accepts concatenated and skippable frames, raw, RLE and compressed blocks, and checksums. No external dictionaries. Unused output bytes serve as literal scratch space. `encode(input, output)` writes checksummed frames using only raw and RLE blocks. |

## Archives

`std.compress.tar` and `std.compress.zip` share `std.compress.archive.File` and `ArchiveError`. Both accept `write(files, output)` and return the used length. Each input record has a relative name without a trailing slash, a data slice, an executable flag and a directory flag. Directories take empty data. Writers omit variable timestamps.

```silk
import std.compress.zip
import std.compress.archive { File, ArchiveError }

fn package(output: &mut [u8]) -> Result<usize, ArchiveError> {
  var files: [1]File = { { "README.txt", "hello", false, false } }
  return zip.write(files[..], output)
}
```

Call `zip.Reader.open(input, limit)` or `tar.Reader.open(input, limit)` with a cumulative uncompressed byte budget. Repeatedly call `next()` through `.Ok(.None)` to check the end records. Members borrow the archive. Stop at the first error.

- ZIP reads stored and DEFLATE files from a single disk, including ZIP64 sizes and offsets, comments and data descriptors. `member.content(output)` checks the decoded size and CRC. The writer requires UTF-8 paths and emits ZIP32, choosing DEFLATE only when smaller.
- TAR reads ordinary files and directories, including ustar prefixes, GNU long names and local pax path and size records. Use `member.path(output)` to join the prefix and name. `member.data` borrows the payload. The writer emits ustar with a name up to 100 bytes and optional prefix up to 155 bytes. Global pax headers, sparse files and stacked extensions are unsupported.
- Neither archive module performs extraction. Both reject links, absolute paths and parent segments. A filesystem host still needs to check duplicate paths, platform-specific names and symlinks already present on disk.
