# Vel standard library

Import a module by its dotted path. A path such as `std.text.utf8` resolves to [text/utf8.vel](text/utf8.vel). A directory with a `mod.vel` file also has a module at the directory path. Choose specific imports when you only need one codec or protocol.

```vel
import std.text.utf8
import std.collections { ByteBuf }
import std.mem.allocator { AllocRef }
import std.mem.system { SystemAllocator }
import std.io

fn main() -> i32 {
  system := SystemAllocator.new();
  out := ByteBuf.new(AllocRef.from(&mut system));
  match utf8.append(&mut out, 0x03BB) {
    .Ok(_) => { io.println(out.asStr()); },
    .Err(_) => { return 1; },
  };
  return 0;
}
```

## Find an API

| Task | Start here |
| --- | --- |
| Allocate, store and search | [Memory and allocators](mem/), [interning](mem/intern.vel), [collections and sorting](collections/), [key hashing](hash/) |
| Calculate and transform | [Numbers](num/), [math](math/), [portable byte lanes](simd/), [affine geometry](geometry/), [colors](color/) |
| Process text | [UTF-8, Unicode, segmentation, bidi, patterns and edit distance](text/), [formatting](fmt/), [Markdown](markdown/) |
| Read or write documents | [JSON and JSON Schema](json/), [TOML](toml/), [YAML](yaml/), [XML](xml/), [MessagePack](msgpack/), [typed schemas](schema/) |
| Work with binary data | [Endian, hex, Base64, UUID and PEM](encoding/), [compression and archives](compress/) |
| Use randomness and cryptography | [OS entropy](random/mod.vel), [seeded generator for simulations](random/seeded.vel), [hashes, HMAC and key derivation](crypto/), [OpenSSL 3 provider](crypto/openssl/) |
| Connect to a service | [Addresses, DNS and sockets](net/), [URI references](uri/mod.vel), [percent and form encoding](uri/percent.vel), [absolute URLs and resolution](url/mod.vel), [HTTP and WebSockets](http/), [TLS and HTTPS](tls/) |
| Measure and schedule | [Clocks, civil time and time zones](time/), [benchmark sampling and statistics](bench/), [traces](trace/), [logs](log/) |
| Read, write and run processes | [Reader and Writer](io/), [files](fs/), [paths](path/), [environment](env/), [processes](proc/), [OS interfaces](os/) |
| Coordinate work | [Runtime](runtime/), [threads](thread/), [synchronization](sync/), [state machines](machine/) |
| Build and test | [CLI](cli/), [build tasks](build/), [testing](testing/), [panic handling](panic/), [version ranges](semver/), [npm configuration](npm/), [Git refs](git/refs.vel) and [packet framing](git/pkt_line.vel) |

## Conventions

- Use snake_case for module paths, PascalCase for types and camelCase for functions and methods. Keep common types available at the parent module where practical.
- Treat `str` and `&[u8]` as borrowed data. Keep the source alive and unchanged while using its views. String byte offsets count from zero and ranges exclude the end. Use `std.text.utf8` for scalar decoding and validation. Use grapheme boundaries for user-visible text selection.
- Use `Option<T>` for ordinary absence and `Result<T, E>` when the caller needs a reason for failure. Iterators that can reject malformed input use `Ok(None)` for the end of input. The original inflate functions use `None` for decoding failure.
- Owned containers take an `AllocRef` and release storage on drop. Keep the allocator alive longer than the container. Start with `new(a)` or `try withCapacity(a, count)`. In collections, `reserve(n)` budgets **additional** items. Reacquire borrowed views after growing a buffer.
- Prefer caller-owned buffers for repeated work. For a codec returning a length, use only that prefix of the destination. An append operation adds to existing output. Check the individual codec's error contract before reusing a partially written buffer.
- Share implementations across modules. Examples include UTF-8 decoding in editor positions and parsers, percent escaping in file URIs and URL components, and slice ordering in the filesystem and build tools.

## Test this checkout

From the repository root, point both the import root and the standard library at this tree. The first command works without OpenSSL. The second requires OpenSSL 3 and includes the HTTPS, TLS, authenticated encryption and signature verification tests.

```sh
vel test --stdlib "$PWD/stdlib" --root "$PWD/stdlib" --include-stdlib-tests --backend=direct -O0 stdlib/tests.vel
vel test --stdlib "$PWD/stdlib" --root "$PWD/stdlib" --include-stdlib-tests --backend=direct -O0 -lssl -lcrypto stdlib/openssl_tests.vel
```

Use `--backend=llvm` to change backends and `-O3` for optimized checks. Add new tests to a reachable module under [the core root](tests.vel) or [the provider root](openssl_tests.vel). The provider suite also runs tests in its dependencies. The [Unicode guide](text/) describes the larger conformance runs.

## Scope and compatibility

These modules adapt parts of [Silk's library](https://github.com/silk-lang/silk/tree/2a50c925b/stdlib/silk) to Vel. See [the Silk license](LICENSE-silk) and the data licenses inside individual modules.

- The network APIs cover blocking TCP and UDP, HTTP/1.x, unfragmented WebSockets and an optional verified TLS client. HTTP/2, connection pools and a TLS server remain open. URL parsing preserves escapes and host spelling. It does not apply IDNA.
- The format guides document supported subsets, including JSON Schema keywords, YAML syntax, XML constructs, Markdown and archive encoders. Set output limits before decompressing untrusted data.
- Git support covers object IDs, reference names, packed references and packet lines. Repository storage and remote operations remain open. npm support reads configuration. Package resolution, workspaces and publication remain separate work.
- The portable byte vectors use integer operations. Architecture-specific intrinsics and automatic CPU dispatch remain open. Host-specific APIs focus on Linux and macOS.
- On Linux x86-64, Vel `77b8c5d` with `--backend=direct -O3` can misread a small nested result such as `Result<Option<u8>, AllocError>`. This can affect the previous value returned by a [map insertion](collections/). Use LLVM or direct `-O0` for that case.
