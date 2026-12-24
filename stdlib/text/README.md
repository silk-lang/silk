# Text in Silk

All positions in the string APIs below are UTF-8 byte offsets, and ranges exclude the end. Use `std.text.utf8.isValid` before processing untrusted input when malformed bytes must be rejected.

| Import | Use |
| --- | --- |
| `std.text.utf8` | `decode(text, pos)` returns a scalar and the next offset. `next(text, &mut pos)` advances on success and returns `Ok(None)` at the end. `encode(cp, dst)` and `append(&mut buf, cp)` reject non-scalars. |
| [`std.text.idna`](IDNA.md) | UTS #46 nontransitional domain conversion and Punycode. For a complete URL see [international hosts](../url/). |
| [`std.text.word_dictionary`](DICTIONARY.md) | Optional Thai, Lao, Khmer and Myanmar boundary data for line breaking. |
| `std.text.unicode` | NFC, NFD, canonical combining class, emoji flags, mirroring and vertical mappings. Normalization preserves invalid bytes for source diagnostics. |
| `std.text.unicode_properties` | Typed Unicode 18.0.0 lookups including `GeneralCategory.of(cp)`, `BidiClass.of(cp)`, joining types and break properties. |
| `std.text.unicode_script` | `Script.of(cp)`, `Script.extensions(cp)`, and four-letter ISO 15924 tag parsing. |
| `std.text.segmentation` | `GraphemeCursor.new()` and `cursor.next(text)` iterate without allocation. `graphemes`, `words` and `sentences` append sorted boundaries to a `Vec<usize>`, including both endpoints once. |
| `std.text.line_break` | `breaks(text, LineOptions.new(), &mut out)` appends UAX #14 break opportunities, including a mandatory end. CSS tailoring and caller-supplied dictionary boundaries are optional. |
| `std.text.bidi` | `BidiAnalysis.new(alloc)` and `analysis.analyze(text, ParagraphDirection.Auto)` resolve logical paragraph and run ranges. `analyzeCodepoints` and `analyzeClasses` use a reusable `BidiWorkspace` and scalar indices. `visualOrder` appends L2 indices for a single unwrapped paragraph. |
| `std.text.script_itemization` | `scripts(alloc, text, &mut out)` appends shaping runs, resolving shared script sets and paired brackets. |
| `std.text.vertical_text` | `orientations(text, &mut out)` appends upright and rotated fallback runs at grapheme boundaries. |

```silk
import std.text.segmentation { GraphemeCursor }

fn main() -> i32 {
  var text: str = "e\xcc\x81🇧🇷"
  var cursor = GraphemeCursor.new()
  if (cursor.next(text) != 3) return 1
  if (cursor.next(text) != text.len) return 1
  return 0
}
```

Segmentation and text layout use U+FFFD for each malformed byte. Keep the same input for a cursor's lifetime. Output vectors append to existing data and may contain a prefix on allocation failure. Clear them to reuse storage. Default word and sentence rules have no language dictionaries or abbreviation lists. For wrapped bidi layout, callers handle line-specific L1 resets, shaping and mirroring.

## Source and verification

The packed tables and algorithms come from [the original Silk library](https://github.com/silk-lang/silk/tree/2a50c925b/stdlib/silk/text), [Unicode License v3](LICENSE-unicode) and [Silk MIT](LICENSE-silk). The packed values in `unicode_data.silk` and enum ordinals in `unicode_properties.silk` are one versioned unit. Regenerate together from [Silk's Unicode data generator](https://github.com/silk-lang/silk/tree/2a50c925b/scripts/unicode) when upgrading. The UTF-8 and normalization integration keeps Silk's permissive treatment of source bytes.

The optional conformance programs use the seven Unicode 18 test files identified in [test.sum](../../tools/unicode/test.sum). Run from the repository root on Linux with Silk on PATH. The fixtures live in a temporary directory, outside the regular test suite.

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
  silk --stdlib "$PWD/stdlib" --root "$PWD/tools" -o "$fixtures/$name" "tools/unicode/$name.silk"
  (cd "$fixtures" && "./$name")
done
```

The runners check grapheme, word, sentence, line break and normalization test rows, bidi character tests and every direction selected by each bidi class test. Use verified fixture files only.

## Comparing and matching text

`std.text.edit_distance` exports `levenshtein`, `optimalStringAlignment` and `damerauLevenshtein`. Each takes an allocator and two strings and counts edits of Unicode scalars. The latter two count adjacent swaps. Only the unrestricted Damerau distance permits editing an already swapped pair. Suffix a name with `Bytes` for binary input. The dynamic program takes quadratic time, linear storage in the shorter byte length, and no heap allocation when at most 64 bytes remain on the shorter side after trimming shared ends.

`std.text.regex` and `std.text.glob` both offer `matches(alloc, pattern, text)` and `compile(alloc, pattern)`. Errors distinguish malformed input, unsupported constructs, resource limits and allocation failure. Neither normalizes or case-folds text.

- Regex is an unanchored, ordered Thompson NFA over Unicode scalars. Reuse a pattern with `pattern.test(alloc, text)` or `pattern.find(alloc, text)`. Matches have byte offsets `start` and `end`. The grammar includes alternation, grouping, character ranges, anchors, word boundaries, decimal counted repetitions and greedy or lazy quantifiers. Word and digit escapes use ASCII. Unicode general category escapes such as `\p{Letter}`, `\P{Nd}` and `[\p{gc=Lu}_]` accept short or long, case-sensitive names. Use `regex.validate(alloc, source)` to check syntax alone, including lookaround, named groups and forward or backward capture references. Names use direct identifier characters. Matching does not support lookaround, named groups, backreferences, flags or capture extraction. The compiler limits nesting to 64 and instructions and ranges to 16,384 each. The matcher keeps the first thread at a given instruction and input offset, so empty alternatives inside repetitions can differ from backtracking engines.
- Globs match complete paths, including dotfiles by default. A compiled pattern supports `pattern.matches(path, Dots.Hide)` or `pattern.matchesWith(path, dots, Separators.SlashOrBackslash)`. Use `*` and `?` within a component, `**` as a whole component, classes such as `[!a-z]`, nested brace lists and leading `!` for negation. Hidden entries require a literal leading dot in hide mode. A class cannot consume a separator. Extglobs and brace ranges are unsupported. Compilation caps expansion at 16 brace decisions per branch, 4,096 total segments and 65,536 bytes. Matching a compiled glob allocates nothing. To find actual files, use [std.fs.glob](../fs/).
