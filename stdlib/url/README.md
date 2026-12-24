# URLs

[`std.url.parse`](mod.silk) borrows the components of an ASCII absolute URL. Use [`std.uri.parse`](../uri/mod.silk) for relative references and opaque URIs. Neither changes host spelling. `url.resolve(a, base, reference)` merges paths and removes literal dot segments. An absolute or authority-relative reference can change origin.

## International domain names

```silk
import std.url.international
import std.mem.system { SystemAllocator }
import std.io

fn main() -> i32 {
  var sys = SystemAllocator.new()
  var a = sys.syncAllocRef().asAllocRef()
  var url = match international.toAscii(a, "https://bücher.example/π") {
    .Ok(s) => s, .Err(_) => { return 1 },
  }
  io.println(url.asStr())
  return 0
}
```

The example prints `https://xn--bcher-kva.example/%CF%80`. This conversion is explicit so an ASCII-only parser can omit the [IDNA tables](../text/IDNA.md). It accepts valid UTF-8, percent-escapes non-ASCII bytes outside the host and keeps existing escapes intact there. The host is decoded once after splitting the authority, then processed with strict Unicode 18 nontransitional IDNA. Bracketed IPv6 literals retain their original spelling.

The converter rejects malformed escapes, legacy numeric address aliases, trailing DNS dots and mapped host delimiters. It follows the library's URI and DNS syntax. It does not implement browser URL repair. Parse the result again before applying origin or credential policy.
