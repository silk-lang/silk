# Silk standard library

Import a module by its dotted path. A path such as `std.text.utf8` resolves to [text/utf8.silk](text/utf8.silk). A directory with a `mod.silk` file also has a module at the directory path. Choose specific imports when you only need one codec or protocol.

```silk
import std.text.utf8
import std.collections { ByteBuf }
import std.mem.allocator { AllocRef }
import std.mem.system { SystemAllocator }
import std.io

fn main() -> i32 {
  var system = SystemAllocator.new()
  var out = ByteBuf.new(system.allocRef())
  match utf8.append(&mut out, 0x03BB) {
    .Ok(_) => { io.println(out.asStr()) },
    .Err(_) => { return 1 },
  }
  return 0
}
```

## Find an API

| Task | Start here |
| --- | --- |
| Allocate, store and search | [Memory and allocators](mem/), [allocation metrics](mem/METRICS.md), [interning](mem/intern.silk), [collections and sorting](collections/), [key hashing](hash/) |
| Calculate and transform | [Numbers](num/), [math](math/), [math with the same bits on every target](math/portable/mod.silk), [numeric vectors and CPU features](simd/), [affine geometry](geometry/), [colors](color/) |
| Process text | [UTF-8, Unicode, segmentation, bidi, patterns and edit distance](text/), [IDNA](text/IDNA.md), [dictionary line breaks](text/DICTIONARY.md), [formatting](fmt/), [Markdown](markdown/) |
| Read or write documents | [JSON and JSON Schema](json/), [TOML](toml/), [YAML](yaml/), [XML](xml/), [MessagePack](msgpack/), [typed schemas](schema/) |
| Work with binary data | [Endian, hex, Base64, UUID, PEM and protobuf wire fields](encoding/), [compression and archives](compress/) |
| Use randomness and cryptography | [OS entropy](random/mod.silk), [seeded generator for simulations](random/seeded.silk), [hashes, HMAC and key derivation](crypto/), [OpenSSL 3 provider](crypto/openssl/) |
| Connect to a service | [Addresses, DNS and sockets](net/), [URI references](uri/mod.silk), [percent and form encoding](uri/percent.silk), [URLs and international hosts](url/), [HTTP/1.1 and WebSockets](http/), [HTTP/2 and HPACK](http/HTTP2.md), [TLS and HTTPS](tls/) |
| Measure and schedule | [Clocks, civil time and time zones](time/), [benchmark sampling and statistics](bench/), [Chrome and Perfetto traces](trace/), [OTLP](trace/OTLP.md), [logs](log/) |
| Read, write and run processes | [buffered I/O and transfers](io/), [files and glob scans](fs/), [paths](path/), [environment](env/), [processes](proc/), [signal watches](os/SIGNALS.md), [OS interfaces](os/) |
| Call a Wasm guest | [Wire codecs, handles, streams and TypeScript](wasm/), [Node example](../examples/wasm_bridge/) |
| Coordinate work | [Runtime](runtime/), [threads](thread/), [synchronization](sync/), [state machines](machine/) |
| Build and test | [CLI](cli/), [build tasks](build/), [testing](testing/), [panic handling](panic/), [version ranges](semver/), [npm configuration](npm/), [Git repositories, objects and protocol v2](git/) |

## Conventions

- Use snake_case for module paths, PascalCase for types and camelCase for functions and methods. Keep common types available at the parent module where practical.
- Treat `str` and `&[u8]` as borrowed data. Keep the source alive and unchanged while using its views. String byte offsets count from zero and ranges exclude the end. Use `std.text.utf8` for scalar decoding and validation. Use grapheme boundaries for user-visible text selection.
- Use `Option<T>` for ordinary absence and `Result<T, E>` when the caller needs a reason for failure. Iterators that can reject malformed input use `Ok(None)` for the end of input. The original inflate functions use `None` for decoding failure.
- Owned containers take an `AllocRef` and release storage on drop. Keep the allocator alive longer than the container. Start with `new(a)` or `try withCapacity(a, count)`. In collections, `reserve(n)` budgets **additional** items. Reacquire borrowed views after growing a buffer.
- Prefer caller-owned buffers for repeated work. For a codec returning a length, use only that prefix of the destination. An append operation adds to existing output. Check the individual codec's error contract before reusing a partially written buffer.
- Share implementations across modules. Examples include UTF-8 decoding in editor positions and parsers, percent escaping in file URIs and URL components, and slice ordering in the filesystem and build tools.

## Contracts

Some functions have [contracts](../docs/verification.md). Prove them from the repository root:

```sh
silk verify --stdlib stdlib --root stdlib stdlib/tests.silk
```

Until the bootstrap compiler reads contracts, each clause must stand on one line and hold no inner braces. See [build-stage1.sh](../tools/build-stage1.sh).

## Test this checkout

From the repository root, point both the import root and the standard library at this tree. The first command works without OpenSSL. The second requires OpenSSL 3 and includes the HTTPS, TLS, authenticated encryption, signature and key agreement tests. The third exercises the optional ICU dictionary tables.

```sh
silk test --stdlib "$PWD/stdlib" --root "$PWD/stdlib" --include-stdlib-tests --backend=direct -O0 stdlib/tests.silk
silk test --stdlib "$PWD/stdlib" --root "$PWD/stdlib" --include-stdlib-tests --backend=direct -O0 -lssl -lcrypto stdlib/openssl_tests.silk
silk test --stdlib "$PWD/stdlib" --root "$PWD/stdlib" --include-stdlib-tests --backend=direct -O0 stdlib/text/word_dictionary_tests.silk
```

Use `--backend=llvm` to change backends and `-O3` for optimized checks. Add new tests to a reachable module under [the core root](tests.silk) or the applicable optional root. Each suite also runs tests in its dependencies. The [Unicode guide](text/) describes the larger conformance runs.

The [standalone regression probe](../tools/stdlib/README.md) checks nested results from map insertion and reading at EOF on Linux x86-64.

## Scope and compatibility

These modules adapt parts of [the original Silk library](https://github.com/silk-lang/silk/tree/2a50c925b/stdlib/silk). See [the Silk license](LICENSE-silk) and the data licenses inside individual modules.

- The network APIs cover blocking TCP and UDP, reusable HTTP/1.1 connections, multiplexed HTTP/2 clients and servers, content decoding, WebSocket sessions and optional TLS streams over OpenSSL 3. The TLS client and server support ALPN and mutual authentication. Use `std.url.international.toAscii` explicitly for Unicode URLs.
- The format guides document supported subsets, including JSON Schema keywords, YAML syntax, XML constructs, Markdown and archive encoders. Set output limits before decompressing untrusted data.
- Git support includes worktree and bare reference snapshots, loose and packed objects, index validation and generation, HTTP reference discovery and protocol v2 fetch. npm reads configuration. Package resolution, workspaces and publication remain separate work.
- Portable vectors use Silk operations. CPU feature queries and packed byte operations are available. Native vectorization depends on the compiler and target. Host-specific APIs focus on Linux and macOS.
