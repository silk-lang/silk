# Markdown fragments

`std.markdown` reads a small Markdown dialect and produces UTF-8 HTML fragments. It has no Loom dependency. It adapts the [Silk modules block cursor](https://github.com/silk-lang/vel-modules/tree/34628a3/markdown) and the [Silk Markdown](https://github.com/silk-lang/silk/tree/2a50c925b/stdlib/silk/markdown) rendering and heading APIs.

```silk
import std.markdown
import std.io
import std.mem.allocator { AllocRef }
import std.mem.system { SystemAllocator }

fn main() -> i32 {
  var sys = SystemAllocator.new()
  var a = AllocRef.from(&mut sys)
  var page = match markdown.renderOwnedWithHeadingIds(a, "# Hello\n\nSee [the guide](/guide).") {
    .Ok(buf) => buf,
    .Err(_) => { return 1 },
  }
  io.println(page.asStr())
  return 0
}
```

`renderOwned(a, source)` omits IDs. `renderInto(&mut buf, source)` appends the same fragment to a reusable ByteBuf. On invalid UTF-8 or allocation failure the previous bytes are preserved. `escapeTextInto` and `escapeAttributeInto` append escaped HTML text and quoted attribute content respectively. They do not validate URL policy.

For a custom renderer, `Cursor.make(source)` borrows the input. Call `next()` until None. Each block exposes `kind`, `body`, `info`, `level` and the half-open byte range `start..end` including markers and the final line ending. Keep the source alive and unchanged. The cursor works on bytes and leaves UTF-8 validation to consumers. `titleOf` returns the first line's title if the file starts with a level-one heading.

## Output policy

- Raw HTML, directives, labels, code and attribute content are escaped. A fenced language token may contain ASCII letters, digits and `_+.-`.
- Destinations must pass `std.uri` parsing. Relative paths, anchors and HTTP(S) URLs without credentials are allowed. Links also accept mailto. Use percent encoding for non-ASCII URL bytes. A rejected destination leaves escaped label text. Protocol-relative URLs are rejected. External images can trigger browser requests. Use an appropriate base URL and content security policy when embedding untrusted content.
- Optional heading IDs start with `md-`. They preserve non-ASCII text, lowercase ASCII, replace spaces with dashes and omit punctuation except hyphens and underscores. Duplicates receive the next available numeric suffix. Feed the original heading body to `Slugger.new(a)` and its `slug` method in document order to reproduce IDs for navigation.

## Scope

Supported blocks include ATX headings, paragraphs, triple-backtick fences, quotes, two-space list levels, leading-pipe tables, `---` rules and `::` directives. List nesting is capped at 32 levels. Inline code, emphasis, strong text, strikethrough, links and images are single-level. Tables split at each pipe. The parser does not implement full CommonMark, a nested syntax tree, reference links, raw HTML passthrough, entity decoding, footnotes or task checkboxes.
