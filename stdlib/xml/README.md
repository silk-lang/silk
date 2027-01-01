# std.xml

Use `XmlDoc.parse(alloc, input)` to read one XML document, including SVG.
The returned tree owns its bytes. IDs are local to the document. Use only IDs
returned by that document, and finish using borrowed strings before dropping it.

```silk
import std.xml { XmlDoc }
import std.mem.allocator { AllocRef }
import std.text

fn hasLink(a: AllocRef, source: str) -> bool {
  var doc = match XmlDoc.parse(a, source) {
    .Ok(v) => v, .Err(_) => { return false },
  }
  var id = match doc.firstChild(doc.root()) {
    .Some(v) => v, .None => { return false },
  }
  return match doc.attributeNs(id, "http://www.w3.org/1999/xlink", "href") {
    .Some(v) => text.startsWith(v, "#"), .None => false,
  }
}
```

- Walk the tree with `parent`, `firstChild` and `nextSibling`. The first child can be a
  whitespace text node. Check `kind` before using a node as an element.
- Use `name` for the qualified name, or `localName` and `namespaceUri` for
  namespace-aware matching. `attribute` matches qualified names, while
  `attributeNs` uses the resolved namespace URI and local name. Default
  namespaces apply to element names only. Attribute enumeration includes
  namespace declarations. Use `attributeName`, `attributeLocalName`,
  `attributeNamespaceUri` and `attributeValue` with a zero-based attribute index.
- Text and attribute values expand the five predefined entities and numeric
  character references. Line endings and attribute whitespace are normalized.
  CDATA becomes a separate text node. Comments and processing instructions
  inside the root element are retained. The XML declaration and comments or
  instructions outside the root are checked and discarded.

## Encoding and limits

The parser accepts XML 1.0 (and reads a later 1.x as 1.0) with UTF-8 (optional BOM) or UTF-16 (required
little-endian or big-endian BOM). For input without a BOM, the leading
XML declaration can also specify `ASCII`, `US-ASCII` or `ISO-8859-1`.
Encoding labels ignore ASCII case. A conflicting BOM or high byte in an
ASCII source is an error. An ASCII source can still use numeric character
references for Unicode text. `encoding()` reports `Utf8`, `Utf16Le`,
`Utf16Be`, `Ascii` or `Latin1`. Views and output are always UTF-8.
The default parser rejects every DOCTYPE. The parser never resolves files
or network resources.

Some SVG tools emit a DOCTYPE even when the document is self-contained.
To accept a bare root name or an external identifier, use
`XmlDoc.parseWithOptions(a, bytes, limits, xml.DoctypePolicy.SkipExternal)`.
One declaration is allowed before the root and its qualified name must
match the root element. A `SYSTEM` or `PUBLIC` identifier is checked and
discarded. `doc.skippedExternalContent()` reports whether an external
identifier was skipped. The tree and serialized output omit the DOCTYPE.
Internal subsets and user-defined entity references remain errors.
No external defaults or validation rules apply.

`XmlDoc.parseWithLimits(a, bytes, limits)` checks `maxInputBytes`,
`maxNodes`, `maxAttributes` and `maxDepth`. The defaults from
`xml.Limits.defaults()` are 64 MiB, one million nodes, one million
attributes and 128 nested elements. Depth is capped at 128 and each
element accepts up to 128 attributes. Input size is measured before
transcoding. Use a bounded allocator to cap total memory for the tree,
temporary UTF-8 transcoding and edits.

## Building and editing

```silk
import std.xml as xml { Attribute, XmlDoc, XmlError }
import std.mem.allocator { AllocRef }
import std.collections.bytes { ByteBuf }

fn title(a: AllocRef, label: str, out: &mut ByteBuf) -> Result<bool, XmlError> {
  var fields: [1]Attribute = { { "xmlns", "http://www.w3.org/2000/svg" } }
  var doc = try XmlDoc.create(a, "svg", fields[..])
  var root = doc.root()
  var child = try doc.appendElement(root, "title", fields[..0])
  try doc.appendText(child, label)
  try doc.setAttribute(root, "xml:lang", "en")
  return xml.stringify(&doc, out)
}
```

Supply raw, decoded text and attribute values. Set namespace declarations
in the attribute slice during element creation. A prefix can be declared
on that same element or inherited from its ancestors. `setAttribute`
updates a matching expanded name, preserving its prefix, or appends a
new attribute. It rejects namespace declaration edits. Existing node IDs
remain valid after edits. Use only external inputs for mutations and
reacquire borrowed views afterward. Repeated replacement retains old
attribute bytes in the document's pool until drop or restore.

Use `appendComment(parent, value)` and `appendInstruction(parent, target, data)`
to add markup. These normalize line endings. Instructions discard leading
whitespace in data. XML forbids `--` or a final hyphen in a comment and
`?>` in instruction data. For instructions like
`<?theme href="icons.svg"?>`, pass the node's value to
`PseudoAttributes.parse(a, data)`. Call `get("href")` on the result to
read the decoded text. `parseWithLimits(a, data, limits)` enforces input
size and attribute count limits, with a maximum of 128 pseudo-attributes.

Take a reusable checkpoint with `var saved = try doc.snapshot(a)` before
a series of edits. Call `try doc.restore(&saved)` to undo changes. A snapshot
owns an independent copy of the tree, byte pool, encoding and limits.
Repeated restores after edits reuse the document's buffers. After a restore,
discard all borrowed views and any IDs created after the checkpoint.

`xml.stringify(&doc, &mut out)` appends compact UTF-8 and restores
the original buffer length on error. It escapes text and attributes
including whitespace that would otherwise be normalized. It preserves
namespace declarations, comments and processing instructions inside
the root. CDATA boundaries and adjacent text node boundaries are lost
on a round trip. The serializer omits the XML declaration and BOM.
