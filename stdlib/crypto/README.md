# Hashes, authentication and key derivation

See [the optional OpenSSL 3 provider](openssl/) for authenticated encryption, signatures and key agreement.

All states and digests use fixed-size inline storage. Slices from `asBytes()` borrow a digest. Keep it alive while using the slice. Copying a keyed state also copies sensitive material. The implementations have interoperability tests and have not undergone independent security review, timing analysis or verified secret erasure.

## Hash selection

Use `std.crypto.digest` when selecting an algorithm at runtime.

```silk
import std.crypto.digest { Hasher }
import std.encoding.hex
import std.io

fn main() -> i32 {
  var state = Hasher.new(.Sha256)
  state.update("a")
  state.update("bc")
  var digest = state.finish()
  var text: [128]u8 = {}
  var n = match hex.encode(digest.asBytes(), text[..]) {
    .Ok(written) => written,
    .Err(_) => { return 1 },
  }
  io.println(text[..n])
  return 0
}
```

`Hasher.finish()` takes a snapshot. `Hasher.hash(algorithm, input)` is the one-shot version. The `Algorithm` variants are listed below.

| Family | Variants |
|---|---|
| FIPS 180-4 | Sha224, Sha256, Sha384, Sha512, Sha512_224, Sha512_256 |
| FIPS 202 | Sha3_224, Sha3_256, Sha3_384, Sha3_512 |
| RFC 7693 | Blake2b512, Blake2b256, Blake2s256 |

For fixed SHA-2 sizes, import the corresponding type from `std.crypto.sha2` and use `new`, `update`, `checkpoint` and `finish` or `hash`. Use a fresh state after calling the fixed-size types' `finish` or `finishInto`. Their digest types offer `asBytes` and `toHex`. BLAKE2 uses sequential unkeyed mode with no salt or personalization.

For extendable output use `std.crypto.sha3.Shake.hashInto(.Shake128, input, out)` or `.Shake256`. Each call to `finishInto` starts at output byte zero.

The separate `std.crypto.sha1` and `std.crypto.md5` modules support legacy protocols and UUIDs. Both algorithms have broken collision resistance. Avoid them for authentication, signatures and password storage.

## Keyed operations

- `std.crypto.hmac.Hmac.authenticate(algorithm, key, message)` returns a digest. Use `Hmac.verify(algorithm, key, message, tag)` for a full binary tag. The comparison visits every equal-length byte pair. Streaming input uses `Hmac.new(algorithm, key)`, `update` and `finish`.
- `std.crypto.hkdf.derive(algorithm, salt, ikm, info, out)` combines RFC 5869 extract and expand. Use high-entropy input key material and context-specific info. The output is limited to 255 times the digest size.
- `std.crypto.pbkdf2.derive(algorithm, password, salt, iterations, out)` implements RFC 8018 PBKDF2-HMAC. Choose a work factor according to deployment policy. The low iteration count in the tests exercises a reference vector.
- `std.random.fillBytes(out)` fills a caller buffer using the OS on Linux and macOS. It requires libc getentropy, including glibc 2.25+ on GNU/Linux. On failure discard the entire output. `nextU64()` returns a random word and `below(upper)` rejects a zero bound and samples uniformly below a positive bound.

Use nonoverlapping input and output buffers. Key derivation and random fills return the number of bytes written or a typed error.

The [original Silk reference](https://github.com/silk-lang/silk/tree/2a50c925b/stdlib/silk/crypto) is distributed under the [MIT license](LICENSE-silk).
