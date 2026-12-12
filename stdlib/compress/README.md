# std.compress

One-shot DEFLATE, zlib and gzip decoding with CRC-32 and Adler-32. Adapted from [Silk's compression library](https://github.com/silk-lang/silk/tree/293548fac42eb400ead2dd9d18bdd6932312835d/stdlib/silk/compress) under its [MIT license](LICENSE).

```vel
import std.compress

fn main() -> i32 {
  raw: [7]u8 = { 1, 2, 0, 253, 255, 104, 105 };
  out: [2]u8 = {};
  n := match compress.inflateRaw(raw[..], out[..]) {
    .Some(count) => count,
    .None => { return 1; },
  };
  return n == 2 && out[0] == 'h' && out[1] == 'i' ? 0 : 2;
}
```

All decoders accept disjoint input and output slices. The output also provides the history window. On success use the returned prefix length. On invalid input or insufficient capacity the result is `.None` and the buffer can be partially written. Choose a maximum output size before calling. The caller owns all buffers.

- `inflateRaw` accepts a single DEFLATE stream with stored, fixed or dynamic blocks.
- `inflateZlib` checks the header, window and Adler-32. Preset dictionaries are unsupported.
- `inflateGzip` accepts consecutive members and checks optional header CRCs, member sizes and CRC-32. Each member starts with a fresh history.
- `crc32` and `adler32` return checksums for one slice. To process multiple slices, pass the previous result to `crc32Update` or `adler32Update`. Start with 0 for CRC-32 and 1 for Adler-32.

These functions do not allocate, compress, read files or decode archive containers.
