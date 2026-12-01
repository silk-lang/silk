# Markdown conformance

The `ci` package's `conformance commonmark` task checks `silk.markdown.document` and
`silk.markdown.html` against all 652 examples of
[CommonMark 0.31.2](https://spec.commonmark.org/0.31.2/) and the 23 examples of the four GFM
syntax extensions, comparing UTF-8 HTML byte for byte, and runs 27 pathological inputs. CI does
not run it. From the repository root, with the compiler to test:

```sh
silk task --manifest-path ci/silk.toml --stdlib stdlib --progress never conformance commonmark --compiler "$(command -v silkc)" --clang "$(command -v clang)"
```

The task builds the runner `src/main.silk` with that compiler, downloads the pinned specifications
once into its step cache, verifies their SHA-256, and runs every case in cached batches on every
processor. It prints counts for each section and every failing example with its expected and
actual HTML.

The runner sets `rawHtml: true`, `unsafeLinks: true`, and `headingIds: false` for reference output.
Its optional second argument selects `safe` (safe rendering), `parse` (strict parse only),
`gfm` (the four GFM syntax extensions), `all` (GFM plus footnotes, frontmatter, and alerts),
`all-safe`, `all-parse`, `text` (strict visible text), or `ids` (strict HTML with heading ids).
A third argument, `discard`, renders as asked but prints only the number of bytes rendered.
Standard output uses a 64 KiB `BufferedWriter`. It accepts valid UTF-8 files and exits with
status 4 for invalid UTF-8, which the public parser's `string` input cannot contain.

The pinned downloads are:

| Input | SHA-256 |
| --- | --- |
| `spec.json` | `d431b29d97b6f73e69d547109cf5081578fac931e72afe95639ebe766c1b2a20` |
| `gfm-0.29-spec.txt` | `7d8e5814befec287ac116786d81ff14e0adc9b13295b4494649e995408fd871c` |

Downloaded data is never executed. The CommonMark specification is licensed under
[CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/).

## GFM and additional syntax

The extension examples come from every example in the four extension sections of
[GFM 0.29-gfm](https://github.github.com/gfm/), in the checksum-pinned
[cmark-gfm 0.29.0.gfm.13 specification source](https://github.com/github/cmark-gfm/blob/0.29.0.gfm.13/test/spec.txt).
They render with `MarkdownOptions.gfm()`: tables 8/8, task list items 2/2, strikethrough 2/2, and
autolink literals 11/11. The task-list examples permit different checkbox serialization, so the
task expects cmark-gfm's exact `type`, `checked`, `disabled`, and `/>` spelling for those two
examples. No example is skipped.

The Disallowed Raw HTML (`tagfilter`) extension is out of scope. Default rendering escapes
all raw HTML. Enabling `rawHtml` emits it verbatim without tag filtering.

`MarkdownOptions.make()` disables every extension. `gfm()` enables only `tables`,
`strikethrough`, `taskLists`, and `autolinkLiterals`. `footnotes`, `frontmatter`, and `alerts`
are independent flags. The standard-library reference documents tree accessors, visible
text, outlines, and reusable slug state in `silk.markdown.text`. HTML `headingIds` defaults
to false and uses the same slugger. Writer rendering requires an allocator for optional
heading-id state, as well as the writer; it does not flush.

Autolink literals include `www.`, `http://`, `https://`, `ftp://`, email addresses,
and cmark-gfm's lowercase `mailto:` and `xmpp:` protocol forms. Existing links and code
suppress literal links. Table cells run the normal inline parser after pipe unescaping,
including pipe escapes inside code spans. Cell and inline spans select the original source.

Footnotes match cmark-gfm's section, numbering, repeat-reference suffixes, and backref
HTML. Definitions use link-label whitespace normalization and Unicode case folding, as
required by this API; this also accepts labels containing spaces that cmark-gfm rejects.
Unreferenced definitions remain accessible in the tree and do not render. Frontmatter
borrows its raw body without YAML or TOML interpretation. Alerts are block containers with
the marker line removed.

A local cmark-gfm 0.29.0.gfm.13 oracle matched all three upstream footnote fixtures,
all 240 generated footnote cases, and 1,330 of 1,332 seeded mixed-inline/table cases. The two retained differences are a lowercase
HTML declaration accepted by CommonMark 0.31.2 but rejected by the older oracle, and a
same-line nested task item (`- 2) [ ] text`) that follows the GFM task-marker rule but is
missed by that oracle. These are not excluded from the specification conformance mode.

## Pathological inputs

Ten pathological inputs use plain CommonMark and seventeen enable every extension: bracket,
emphasis, backtick, angle, quote, list, reference and link-opener storms, pipe and tilde storms,
10,000-column tables with 50 full rows, a table with many short rows, 100,000 footnote openers,
100,000 definitions and references, cyclic footnotes, URL/domain/email/parenthesis/entity storms,
decoded email text, 256 nested quote/alert containers, a 10 MB unclosed frontmatter opener, and
escaped extension runs. The runner must parse and render each and exit with status 0 within 20
seconds, a bound only quadratic or worse behavior exceeds. Corpus programs assert results and
source/tree invariants without time bounds.

## Representation and work limits

`MarkdownDocument<'source>` borrows its UTF-8 source. A flat `List<MarkdownNode>` owns the
nodes; their public ids index the final preorder arena. Literal payloads select either a
source range or one shared decoded `Bytes` buffer. Temporary input buffers, source-piece
maps, delimiter and bracket stacks, and the backtick cache are reused across leaf blocks.
There are no persistent allocations per node. Final compaction remaps tree links after
inline wrapping and merges adjacent compatible text ranges.

Blocks use line scanning and open-container matching; leaf content keeps source-piece maps
so inline spans remain original byte offsets across stripped container prefixes and lazy
continuations. Inline parsing uses delimiter and bracket stacks, the `openers_bottom`
optimization, a backtick-run length index, and a 256-entry special-byte lookup table.
Line-end search and HTML escape scanning use the standard library's SIMD operations.

`MarkdownOptions.maxNesting` defaults to 256. Excess container or inline nesting remains
paragraph or literal content. Destination parentheses have a depth bound of 32. Inline
lookahead has a work allowance of 16 times a leaf's byte length plus 1024; reference
payload reuse has a document-wide allowance of 16 times source length plus 65,536. When
an allowance is spent, the affected candidate remains literal text. Reference definitions
use normalized Unicode labels in a hash index; duplicate definitions keep the first value.
Footnotes have a separate normalized-label index. A preorder walk counts each reference once,
including references inside definitions, so self-references and cycles terminate. Table rows allocate only their
actual output cells. As in cmark-gfm, tables stop accepting rows after the count of padded
cells exceeds 524,288; the next line returns to ordinary block parsing.

Unicode label folding reuses the existing Unicode 17.0.0 tables through
`UnicodeCase.fold` in `silk.text.regex_unicode`. Its `CaseMapping` result holds up to three
scalars. Label normalization collapses only spaces, tabs, and line endings. The 999-character
label limit counts Unicode characters rather than UTF-8 bytes. Delimiter flanking uses
Unicode `Zs` for whitespace and the `P` and `S` general categories for punctuation.

## Entity generation

Run `scripts/markdown/generate-entities` to regenerate `stdlib/silk/markdown/entities.silk`.
The generator follows `scripts/unicode/`: an executable Python script, checksum-pinned
upstream input cached under `build/`, and a generated Silk module with provenance in its
header. It reads [WHATWG entities.json](https://html.spec.whatwg.org/entities.json), pinned
to SHA-256 `d741d877ac77c4194c4ad526b5b4a19aef8dfe411ab840a466891cdbb9f362e6`.
All 2231 names are stored as sorted NUL-separated UTF-8 records plus little-endian offsets.
Lookup is allocation-free binary search. The Markdown scanner requires the semicolon.

## Slug lowercase data

`scripts/markdown/generate-slug-lowercase` generates private exceptions in
`stdlib/silk/markdown/text.silk` from checksum-pinned Unicode 17.0.0 `UnicodeData.txt`,
`SpecialCasing.txt`, `CaseFolding.txt`, and `DerivedCoreProperties.txt`. It reuses the
stdlib's case-fold mapping and stores only differences needed for lowercase conversion
and final-sigma context properties. `--check` verifies reproducibility. Downloads use
`build/markdown/` and are never executed. Unicode data is covered by the
[Unicode License v3](https://www.unicode.org/license.txt).
