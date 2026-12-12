# std.xml

Use `XmlDoc.parse(alloc, input)` to read one UTF-8 XML document, including SVG.
The returned tree owns its bytes. IDs are local to the document. Use only IDs
returned by that document, and finish using borrowed strings before dropping it.

```vel
import std.xml { XmlDoc }
import std.mem.allocator { AllocRef }
import std.text

fn hasLink(a: AllocRef, source: str) -> bool {
  doc := match XmlDoc.parse(a, source) {
    .Ok(v) => v, .Err(_) => { return false; },
  };
  id := match doc.firstChild(doc.root()) {
    .Some(v) => v, .None => { return false; },
  };
  return match doc.attributeNs(id, "http://www.w3.org/1999/xlink", "href") {
    .Some(v) => text.startsWith(v, "#"), .None => false,
  };
}
```

- Walk children with `firstChild` and `nextSibling`. The first child can be a
  whitespace text node. Check `kind` before using a node as an element.
- Use `name` for the qualified name, or `localName` and `namespaceUri` for
  namespace-aware matching. `attribute` matches qualified names, while
  `attributeNs` uses the resolved namespace URI and local name. Default
  namespaces apply to element names only. Attribute enumeration includes
  namespace declarations.
- Text and attribute values expand the five predefined entities and numeric
  character references. Line endings and attribute whitespace are normalized.
  CDATA becomes a separate text node. Comments and processing instructions
  inside the root element are retained. The XML declaration and comments or
  instructions outside the root are checked and discarded.

The parser accepts XML 1.0 names and UTF-8 with an optional BOM. It rejects
DTDs, user-defined entities, UTF-16, other declared encodings, more than 128
nested elements and more than 128 attributes per element. No files or network
resources are fetched. Parsing builds an in-memory tree, so cap the input
length or use a bounded allocator when processing untrusted files.
