# Internationalized domain names

Use `std.text.idna` for UTS #46 nontransitional processing with Unicode 18.0.0. Both conversions return an owned `ByteBuf` or a typed `IdnaError`. Keep the allocator alive while using the buffer. A failed conversion exposes no partial name.

```silk
import std.text.idna
import std.mem.allocator { AllocRef }
import std.mem.system { makeSystemAllocator }
import std.io

fn main() -> i32 {
  var system = makeSystemAllocator()
  var a = AllocRef.from(&mut system)
  var host = match idna.toAscii(a, "Bücher.example", idna.Options.strict()) {
    .Ok(name) => name, .Err(_) => { return 1 },
  }
  io.println(host.asStr()) // xn--bcher-kva.example
  return 0
}
```

- `toAscii` maps and normalizes UTF-8, validates each label and returns the ASCII form. `toUnicode` decodes `xn--` labels and checks that the decoded text already satisfies NFC and the mapping rules. Both check the entire domain for bidirectional text and validate joiner context. A valid name may still be visually confusable with another domain.
- `Options.strict()` enables hyphen checks, bidirectional rules, joiner checks, STD3 ASCII restrictions and DNS length checks. For ASCII conversion, every label must contain 1–63 bytes and the whole name must contain 1–253 bytes. Remove a trailing root dot before strict ASCII conversion. Strict Unicode display permits one final root dot on a nonempty domain and checks for empty labels without enforcing the ASCII size limits.
- `toAscii2008(a, domain)` applies strict nontransitional mapping and checks each decoded label against the IDNA2008 permitted code points and contextual rules. It also verifies canonical A-label encoding. Use this for international hostnames in JSON Schema.
- `Options.lenient()` retains bidirectional and joiner checks. URL callers must separately reject empty hosts and forbidden host characters after mapping. Pass a domain name without a scheme, port or IP literal. Percent decoding belongs to the URL parser.
- `punycodeEncode(a, utf8)` and `punycodeDecode(a, encoded)` expose RFC 3492 on a single string without an `xn--` prefix or domain processing. The raw encoding of `abc` is `abc-`.
- The implementation bounds work to 16,384 mapped bytes per domain and 4,096 scalars per label or raw Punycode operation. Exceeding a bound or the encoder's 32-bit delta range returns `LimitExceeded`. Malformed UTF-8, invalid Punycode, label errors, disallowed characters, bad joiners, bidi failures, DNS lengths and allocation failures have distinct error variants.

## Data and verification

The packed mapping data comes from [Silk 2a50c925b](https://github.com/silk-lang/silk/blob/2a50c925b/stdlib/silk/text/idna_data.silk) and [Unicode 18.0.0](https://www.unicode.org/Public/18.0.0/idna/IdnaMappingTable.txt). See [LICENSE-silk](LICENSE-silk) and [LICENSE-unicode](LICENSE-unicode). Update this table with the normalization and character property tables.

The IDNA2008 PVALID ranges used only by `toAscii2008` come from the same Silk source, with Unicode 16.0.0 data from idna v3.11. See [LICENSE-idna](LICENSE-idna) for the BSD 3-Clause notice. Preserve it in binary distributions.

The [optional runner](../../tools/unicode/idna.silk) checks all 6,396 rows of the Unicode IDNA test file. It compares Unicode and nontransitional ASCII results for valid inputs and checks rejection for invalid inputs. It excludes the deprecated transitional columns. Run from the repository root on Linux with Silk on PATH.

```sh
set -e
fixtures=$(mktemp -d)
curl -fsSL https://www.unicode.org/Public/18.0.0/idna/IdnaTestV2.txt -o "$fixtures/IdnaTestV2.txt"
(cd "$fixtures" && echo '0236b75c5b20dfd857b3b5cf75509887959d6ab00d6c7bda9b7dc3df518c1fde  IdnaTestV2.txt' | sha256sum -c -)
silk --stdlib "$PWD/stdlib" --root "$PWD/tools" -o "$fixtures/idna" tools/unicode/idna.silk
(cd "$fixtures" && ./idna)
```
