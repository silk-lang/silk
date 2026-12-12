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

## Typed records

`std.schema.yaml` re-exports the parser and the `std.json.typed` codec.
Parse once and retain the document while reading any decoded strings.
This keeps quoted escapes and multiline text valid even after the original
source is released.

```vel
import std.schema.yaml
import std.schema { Schema, builder, build, field }
import std.mem.allocator { AllocRef }

struct Service { pub name: str, pub port: u16 }
const SERVICE: Schema<Service> = build<Service>(field<Service>(builder<Service>(), .port,
  { .alias = "listen", .hasMinInt = true, .minInt = 1 }));

fn port(a: AllocRef) -> Option<u16> {
  doc := match yaml.parse(a, "name: api\nlisten: 443") {
    .Ok(v) => v, .Err(_) => { return .None; },
  };
  service: Service = {};
  match yaml.decodeWithSchema(SERVICE, &doc, &mut service) {
    .Ok(_) => { return .Some(service.port); },
    .Err(_) => { return .None; },
  };
}
```

- Use `decode(&doc, &mut value)` for a complete document or
  `decodeNode(&doc, id, &mut value)` for a subtree. The destination must be
  Copy. An error leaves its previous value intact.
- Use `encodeToBuf(&value, &mut out)` to append one JSON-compatible flow
  value to a `ByteBuf`. Errors restore the original length.
- `decodeWithSchema` and `encodeWithSchemaToBuf` apply top-level
  `std.schema` field aliases and validation. Unknown fields, duplicate
  fields, alias collisions and missing nonoptional fields are errors.
  Missing optional fields and null both decode as `None`.
- Supported values include structs with public fields, fixed-length arrays,
  options, booleans, UTF-8 strings, integers representable as i64, finite
  floats and enums. A bare variant is a string and a payload variant is a
  one-key object. Quote numeric-looking strings. Integer narrowing uses
  range checks. Float fields accept integer inputs with possible rounding.
