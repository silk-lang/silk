# Dictionary line breaks

Use `std.text.word_dictionary` with `std.text.line_break` for Thai, Lao, Khmer and Myanmar text. This example adds the Thai table only. The first line can end after ภาษา at byte 12. The final break is mandatory at byte 21.

```silk
import std.text.word_dictionary as dictionary { Dictionaries }
import std.text.word_dictionary_thai as thai
import std.text.line_break as line_break { BreakOpportunity, LineOptions }
import std.collections { Vec }
import std.mem.allocator { AllocRef }
import std.mem.system { makeSystemAllocator }

fn main() -> i32 {
  var sys = makeSystemAllocator()
  var a = AllocRef.from(&mut sys)
  var tables: Dictionaries = {}
  tables.thai = thai.dictionary()
  var offsets = Vec<usize>.new(a)
  var lines = Vec<BreakOpportunity>.new(a)
  var s: str = "ภาษาไทย"
  match dictionary.words(s, &tables, &mut offsets) {
    .Ok(_) => {}, .Err(_) => { return 1 },
  }
  match line_break.breaksWithDictionary(s, LineOptions.new(), offsets.asSlice(), &mut lines) {
    .Ok(_) => {}, .Err(_) => { return 2 },
  }
  return lines.len() == 2 && lines.asSlice()[0].offset == 12 ? 0 : 3
}
```

Import `std.text.word_dictionary_icu` and initialize `var tables = word_dictionary_icu.all()` for all four languages. The matcher, default line breaker and regular segmentation APIs import no dictionaries. The optional packed data totals about 1.5 MB. No ICU installation is needed.

| Field | Table module | Words |
| --- | --- | ---: |
| `thai` | `std.text.word_dictionary_thai` | 26,383 |
| `lao` | `std.text.word_dictionary_lao` | 30,550 |
| `khmer` | `std.text.word_dictionary_khmer` | 81,028 |
| `myanmar` | `std.text.word_dictionary_myanmar` | 41,120 |

`words` appends sorted UTF-8 byte offsets including both endpoints once. Clear the output vector before reuse. The ICU algorithm uses three-word lookahead and language-specific handling for unknown text, combining marks and Thai suffixes. Unselected language runs and unrelated text stay unsplit internally. Malformed UTF-8 advances by one byte. For general UAX #29 segmentation use `std.text.segmentation.words`.

## Sources and optional tests

The engine and packed tries come from [Silk 2a50c925b](https://github.com/silk-lang/silk/tree/2a50c925b/stdlib/silk/text) and [ICU 78.1](https://github.com/unicode-org/icu/tree/049e0d6a420629ac7db77256987d083a563287b5/icu4c/source). The generated table headers record each source dictionary checksum. See [LICENSE-icu](LICENSE-icu) and [LICENSE-silk](LICENSE-silk).

The [separate test root](word_dictionary_tests.silk) checks integration with line breaking and 51 cases from ICU's `rbbitst.txt` via [Silk's reference corpus](https://github.com/silk-lang/silk/tree/2a50c925b/corpus/native/unicode-word-dictionary). Run from the repository root.

```sh
silk test --stdlib "$PWD/stdlib" --root "$PWD/stdlib" --include-stdlib-tests stdlib/text/word_dictionary_tests.silk
```
