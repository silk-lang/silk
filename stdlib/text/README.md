# Text in Vel

All positions in the string APIs below are UTF-8 byte offsets, and ranges exclude the end. Use `std.text.utf8.isValid` before processing untrusted input when malformed bytes must be rejected.

| Import | Use |
| --- | --- |
| `std.text.utf8` | `decode(text, pos)` returns a scalar and the next offset. `next(text, &mut pos)` advances on success and returns `Ok(None)` at the end. `encode(cp, dst)` and `append(&mut buf, cp)` reject non-scalars. |
| `std.text.unicode` | NFC, NFD, canonical combining class, emoji flags, mirroring and vertical mappings. Normalization preserves invalid bytes for source diagnostics. |
| `std.text.unicode_properties` | Typed Unicode 18.0.0 lookups including `GeneralCategory.of(cp)`, `BidiClass.of(cp)`, joining types and break properties. |
| `std.text.unicode_script` | `Script.of(cp)`, `Script.extensions(cp)`, and four-letter ISO 15924 tag parsing. |
| `std.text.segmentation` | `GraphemeCursor.new()` and `cursor.next(text)` iterate without allocation. `graphemes`, `words` and `sentences` append sorted boundaries to a `Vec<usize>`, including both endpoints once. |
| `std.text.line_break` | `breaks(text, LineOptions.new(), &mut out)` appends UAX #14 break opportunities, including a mandatory end. CSS tailoring and caller-supplied dictionary boundaries are optional. |
| `std.text.bidi` | `BidiAnalysis.new(alloc)` and `analysis.analyze(text, ParagraphDirection.Auto)` resolve logical paragraph and run ranges. `analyzeCodepoints` and `analyzeClasses` use a reusable `BidiWorkspace` and scalar indices. `visualOrder` appends L2 indices for a single unwrapped paragraph. |
| `std.text.script_itemization` | `scripts(alloc, text, &mut out)` appends shaping runs, resolving shared script sets and paired brackets. |
| `std.text.vertical_text` | `orientations(text, &mut out)` appends upright and rotated fallback runs at grapheme boundaries. |

```vel
import std.text.segmentation { GraphemeCursor }

fn main() -> i32 {
  text: str = "e\xcc\x81🇧🇷";
  cursor := GraphemeCursor.new();
  if (cursor.next(text) != 3) return 1;
  if (cursor.next(text) != text.len) return 1;
  return 0;
}
```

Segmentation and text layout use U+FFFD for each malformed byte. Keep the same input for a cursor's lifetime. Output vectors append to existing data and may contain a prefix on allocation failure. Clear them to reuse storage. Default word and sentence rules have no language dictionaries or abbreviation lists. For wrapped bidi layout, callers handle line-specific L1 resets, shaping and mirroring.

## Source and verification

The packed tables and algorithms come from [Silk 2a50c925b](https://github.com/silk-lang/silk/tree/2a50c925b/stdlib/silk/text), [Unicode License v3](LICENSE-unicode) and [Silk MIT](LICENSE-silk). The packed values in `unicode_data.vel` and enum ordinals in `unicode_properties.vel` are one versioned unit. Regenerate together from [Silk's Unicode data generator](https://github.com/silk-lang/silk/tree/2a50c925b/scripts/unicode) when upgrading. The UTF-8 and normalization integration keeps Vel's permissive treatment of source bytes.

The optional conformance programs use the seven Unicode 18 test files identified in [test.sum](../../tools/unicode/test.sum). Run from the repository root on Linux with Vel on PATH. The fixtures live in a temporary directory, outside the regular test suite.

```sh
set -e
fixtures=$(mktemp -d)
mkdir -p "$fixtures/auxiliary"
while read -r hash path; do
  curl -fsSL "https://www.unicode.org/Public/18.0.0/ucd/$path" -o "$fixtures/$path"
done < tools/unicode/test.sum
manifest="$PWD/tools/unicode/test.sum"
(cd "$fixtures" && sha256sum -c "$manifest")
for name in boundaries bidi; do
  vel --stdlib "$PWD/stdlib" --root "$PWD/tools" -o "$fixtures/$name" "tools/unicode/$name.vel"
  (cd "$fixtures" && "./$name")
done
```

The runners check grapheme, word, sentence, line break and normalization test rows, bidi character tests and every direction selected by each bidi class test. Use verified fixture files only.
