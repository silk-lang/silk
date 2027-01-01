# std.yaml

`yaml.parse(alloc, source)` reads one UTF-8 configuration document into an
owned `std.json.JsonDoc`. Use the same accessors, entry iterators and JSON
Schema checks for YAML and JSON. Mapping keys are strings. Duplicate keys are
rejected after decoding escapes.

```silk
import std.yaml
import std.mem.allocator { AllocRef }

fn port(a: AllocRef, source: str) -> Option<u64> {
  var doc = match yaml.parse(a, source) {
    .Ok(v) => v, .Err(_) => { return .None },
  }
  return doc.getU64(doc.root(), "port")
}
```

## Documents and syntax

- Use `parseAll(alloc, source)` for a stream of documents. It returns
  `Vec<JsonDoc>` in source order. Start each subsequent document with
  `---` in column zero. A document may end with `...`. The `%YAML 1.2`
  version directive requires a document start marker.
- Block mappings and sequences can be nested. Flow collections can span
  lines and contain comments. Use spaces for indentation. The colon of a
  plain key needs a space behind it: the key of `{a:1}` is `a:1`, and has no
  value. A key without a value is an error in a flow mapping, and so is
  `key: value` directly in a flow sequence. Quote ambiguous strings for
  interoperability.
- Single quotes are doubled. Double quotes support JSON and YAML escapes
  including `\x`, `\u` and `\U`. Quoted lines and indented plain
  continuations fold line breaks. Literal and folded block scalars accept
  indentation indicators 1–9 and default, strip or keep chomping.
- Plain scalars resolve as null, booleans, decimal numbers, unsigned octal
  or hexadecimal integers, or strings. Decimal tokens use the JSON
  document's exact numeric representation. Octal and hex values must fit
  in `u64`. A non-specific `!` or `!!str` forces text. The scalar tags
  `!!int`, `!!float`, `!!bool` and `!!null` require a matching value.
- A value can carry an anchor. Later aliases expand to copies of the most
  recent value with that name. Anchors reset at document boundaries.
  Unknown and recursive aliases are errors. A mapping key named `<<`
  stays an ordinary key.

```silk
import std.yaml
import std.mem.allocator { AllocRef }
import std.collections.bytes { ByteBuf }

fn expand(a: AllocRef, out: &mut ByteBuf) -> Result<bool, yaml.YamlError> {
  var source: str = "base: &config {port: 443}\nproduction: *config"
  var limits = yaml.Limits.defaults()
  limits.maxAliasBytes = 4096
  var doc = try yaml.parseWithLimits(a, source, limits)
  return yaml.stringifyBlock(&doc, out)
}
```

## Writing

`yaml.stringify(&doc, &mut out)` appends JSON-compatible YAML 1.2 flow syntax.
`yaml.stringifyBlock(&doc, &mut out)` writes a two-space indented document
with quoted keys and strings. Multiline text uses literal style where
possible. Both restore the original buffer length on error. Comments,
anchor names and original formatting are discarded. Pass the slice from
`docs.asSlice()` to `stringifyAll` to write a stream of block documents.

Use `Emitter.new(&mut out)` for incremental output without building a tree.

```silk
import std.yaml
import std.collections.bytes { ByteBuf }

fn config(out: &mut ByteBuf) -> Result<bool, yaml.YamlError> {
  var writer = yaml.Emitter.new(out)
  try writer.beginMapping()
  try writer.key("ports")
  try writer.beginSequence()
  try writer.u64Val(80)
  try writer.u64Val(443)
  try writer.endSequence()
  try writer.endMapping()
  return writer.finish()
}
```

- Write scalars with `nullVal`, `boolVal`, `i64Val`, `u64Val`, `f64Val`
  and `strVal`. Each value starts its own sequence item automatically.
  Each mapping entry requires a key followed by a value. The caller is
  responsible for unique keys. Use `value(&doc, id)` to include a subtree.
- `f64Val` accepts finite floats and uses the JSON writer's 16-digit
  formatting. Use `value` with a parsed decimal to preserve exact digits.
- Close all collections, then call `nextDocument()` to add another document
  or `finish()` to complete the stream. An empty document becomes `null`.
  A failed operation restores its starting state and buffer length.
  Earlier successful operations remain in the buffer.

## Limits

`parseWithLimits` and `parseAllWithLimits` accept `yaml.Limits`. Their
defaults allow 16 MiB of input, 65,536 anchor declarations, 4,096
documents and 1 MiB of cumulative alias copies measured in the
intermediate JSON buffer. The budgets apply to a whole stream.
Setting `maxAliasBytes` to zero disallows all alias expansion. Use a
bounded allocator for a total memory cap. Collection depth is limited
to 128. The parser handles a configuration-oriented subset. It omits
custom tags, tag directives, non-finite numbers, aliases as keys,
complex mapping keys and merge semantics.

## Typed records

`std.schema.yaml` re-exports the parser and the `std.json.typed` codec.
Parse once and retain the document while reading any decoded strings.
This keeps quoted escapes and multiline text valid even after the original
source is released.

```silk
import std.schema.yaml
import std.schema as Schema
import std.mem.allocator { AllocRef }

struct Service<'a> { pub name: str<'a>, pub port: u16 }
const ServiceSchema = Schema.Struct<Service>({
  .port = Schema.Int |> Schema.atLeast(1) |> Schema.fromKey("listen"),
})

fn port(a: AllocRef) -> Option<u16> {
  var doc = match yaml.parse(a, "name: api\nlisten: 443") {
    .Ok(v) => v, .Err(_) => { return .None },
  }
  var service: Service = {}
  match yaml.decodeWithSchema(ServiceSchema, &doc, &mut service) {
    .Ok(_) => { return .Some(service.port) },
    .Err(_) => { return .None },
  }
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
  options, booleans, UTF-8 strings, signed and unsigned integers up to 64 bits, finite
  floats and enums. A bare variant is a string and a payload variant is a
  one-key object. Quote numeric-looking strings. Integer narrowing uses
  range checks. Float fields accept integer inputs with possible rounding.
