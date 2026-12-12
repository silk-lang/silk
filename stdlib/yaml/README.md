# std.yaml

`yaml.parse(alloc, source)` reads one UTF-8 configuration document into an
owned `std.json.JsonDoc`. Use the same accessors, entry iterators and JSON
Schema checks for YAML and JSON. Mapping keys are strings. Duplicate keys are
rejected after decoding escapes.

```vel
import std.yaml
import std.mem.allocator { AllocRef }

fn port(a: AllocRef, source: str) -> Option<u64> {
  doc := match yaml.parse(a, source) {
    .Ok(v) => v, .Err(_) => { return .None; },
  };
  return doc.getU64(doc.root(), "port");
}
```

This subset supports indented maps and sequences, sequence items beginning
with a mapping, single-line flow collections, comments, optional standalone
document markers, quoted and plain scalars and literal or folded block
scalars with default, strip or keep chomping. Use JSON escapes in double
quotes. Single quotes are doubled. Null, boolean, decimal, octal and hex
scalars use the JSON document's machine-number representation.

`yaml.stringify(&doc, &mut out)` appends JSON-compatible YAML 1.2 flow syntax.
Comments, scalar spellings and original layout are discarded.

For interoperability, use spaces for indentation, put a space after the
mapping colon and quote ambiguous strings. Avoid tags, directives, anchors,
aliases, merge semantics, complex keys, explicit indentation indicators,
multiple documents, multiline flow collections, multiline quoted or plain
scalars, and non-finite numbers. The implementation is intended for this
subset and does not establish conformance of arbitrary YAML. Collection
nesting is limited to 128. Parsing uses an intermediate JSON byte buffer.
