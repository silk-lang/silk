# JSON documents and validation

`JsonDoc.parse(alloc, bytes)` builds a dynamic tree. `doc.entries(id)` walks
object entries or array elements in linear time. Each entry has a borrowed
`key` and a `val` node ID. Array entries have empty keys. Scalars yield no
entries. `std.schema.json` reads or writes typed records directly. Use
`std.json.typed` for [typed access to an existing JSON or YAML tree](../yaml/README.md#typed-records).
`JsonDoc.fromString(alloc, text)` copies already decoded string bytes into
a single-node document. `JsonDoc.parseMany(alloc, inputs)` takes a slice of
separate JSON texts and returns a document with one array element per input.

A text is strict RFC 8259 JSON in valid UTF-8, shorter than 4 GiB, with at most
128 arrays and objects inside each other. A document keeps a copy of it, so the
text may go away. `doc.nodeCount()` counts the values and the keys.

`std.json.scan` finds brackets, commas, colons and the starts of strings and
numbers 64 bytes at a time, in windows that fit the first cache, and
`std.json.tree` makes 16-byte nodes of them. On x86-64 the first parse chooses
between code for AVX-512 with VBMI2, for AVX2, and for any processor.
[`tools/json/bench.silk`](../../tools/json/README.md#benchmark) measures it.

## Exact numbers

`JsonDoc.parse` keeps the original spelling of every number in the document.
`stringify` reproduces it, including trailing zeros, negative zero and large
exponents. Use `doc.asNumber(id)` for a borrowed `std.json.Number`, or
`Number.parse(text)` for an independent view of a strict JSON number token.
Keep the source alive and unchanged while using a view.

```silk
import std.json { Number }
import std.mem.allocator { AllocRef }

fn exactCents(a: AllocRef, input: str) -> bool {
  var amount = match Number.parse(input) { .Ok(n) => n, .Err(_) => { return false }, }
  var cent = match Number.parse("0.01") { .Ok(n) => n, .Err(_) => { return false }, }
  return match amount.multipleOf(a, &cent) { .Ok(v) => v, .Err(_) => false, }
}
```

- `number.source()` borrows the token. `compare(&other)` returns -1, 0 or 1
  in mathematical order. `isInteger()`, `asI64()` and `asU64()` on a number
  recognize mathematically integral values including `1.0` and `10e-1`.
  Integer conversion fails on fractions and overflow.
- `multipleOf(alloc, &divisor)` uses decimal integer arithmetic with storage
  proportional to significand sizes. It returns false for a nonpositive
  divisor. Long division can take quadratic time in significand length.
- `JsonDoc.asI64`, `JsonDoc.asU64` and the integer fields of `std.json.typed`
  require integer token syntax. Unsigned fields support the full u64 range.
  The existing node kinds are preserved. Plain integers fitting i64 use
  `Int`. Other numbers use `Float`, even when their mathematical value is
  integral. `asF64` is the nearest `f64`, ties to even, and returns None on
  overflow. Use `asNumber` for exact arithmetic.

## std.json.pointer

Use `pointer.resolve(alloc, &doc, "/services/0/name")` for an RFC 6901
JSON Pointer or `pointer.resolveFragment(alloc, &doc, "#/services/0/name")`
for a URI fragment. An empty pointer or `#` selects the root. Percent escapes
in a fragment are decoded before splitting, then each token is unescaped
once (`~1` for slash and `~0` for tilde). Array indices are unsigned decimal
with no leading zero except `0`. Duplicate matches in the same object return
`Ambiguous`. A returned node ID belongs to the original document. Use
`pointer.resolveFrom(alloc, &doc, id, path)` for a pointer rooted at `id`.

## std.json.schema

```silk
import std.json { JsonDoc }
import std.json.schema { Schema }
import std.mem.allocator { AllocRef }

fn check(a: AllocRef, value: &JsonDoc) -> bool {
  var rule = match Schema.parse(a, "{\"type\":\"integer\",\"minimum\":1}") {
    .Ok(v) => v, .Err(_) => { return false },
  }
  return match rule.validate(a, value) { .Ok(v) => v, .Err(_) => false }
}
```

Parse the schema once and reuse it across documents, including values from
`std.yaml`. The entire schema is checked up front. A failed assertion returns
`.Ok(false)`. Malformed schemas, duplicate decoded keys, invalid UTF-8,
unsupported keywords or dialects and allocation failures return `.Err`.
Validation uses scratch memory for duplicate key detection, property name
documents and pattern matching.

Supported draft 2020-12 keywords include the following.

- `type`, `const`, `enum`, boolean schemas, `allOf`, `anyOf`, `oneOf`, `not`,
  `if`, `then`, `else`
- `properties`, `patternProperties`, `propertyNames`, `additionalProperties`,
  `required`, `dependentRequired`,
  `dependentSchemas`, `minProperties`, `maxProperties`, plus legacy
  `definitions` and both forms of `dependencies`
- `prefixItems`, `items`, `contains`, `minContains`, `maxContains`, `minItems`,
  `maxItems`, `uniqueItems`, `unevaluatedItems`, `unevaluatedProperties`
- `pattern`, plus `minLength` and `maxLength` counting Unicode scalar values
- `minimum`, `maximum`, `exclusiveMinimum`, `exclusiveMaximum`, and
  `multipleOf` with any positive decimal divisor
- `$schema` for the 2020-12 dialect, `$vocabulary`, `$id`, `$defs`, `$ref`, `$anchor`,
  `$dynamicRef`, `$dynamicAnchor`, `$comment`, `title`,
  `description`, `default`, `examples`, `deprecated`, `readOnly`, `writeOnly`.
  Annotations do not change the instance.
- `format`, `contentEncoding`, `contentMediaType`, `contentSchema`. The
  validator checks keyword shapes and leaves encoded content untouched.

### References and patterns

`Schema.parse` resolves local references up front, including those in inactive
branches. Targets must be schema locations. Use `#` or an empty reference for
the current resource root, `#/$defs/name` for a JSON Pointer, or `#name`
for an anchor. An embedded `$id` starts a new resource. Anchors must be
unique within each resource. `$dynamicRef` targeting a `$dynamicAnchor`
by name picks the outermost matching resource in the active evaluation.

Supply other documents explicitly with `Schema.parseWithResources`.
Relative references use the enclosing resource URI as a base. Absolute
identifiers and retrieval URIs are matched by spelling. The validator
never performs I/O.

```silk
import std.json.schema { Schema, Resource }
import std.mem.allocator { AllocRef }

fn load(a: AllocRef) -> bool {
  var docs: [1]Resource = {
    { "https://example.org/id", "{\"type\":\"integer\"}" },
  }
  var source = "{\"$id\":\"https://example.org/root\",\"$ref\":\"id\"}"
  return match Schema.parseWithResources(a, source, docs[..]) {
    .Ok(_) => true, .Err(_) => false,
  }
}
```

```json
{
  "$ref": "#node",
  "$defs": {
    "node": {
      "$anchor": "node",
      "type": "object",
      "required": ["value"],
      "properties": {
        "value": { "type": "integer" },
        "children": { "type": "array", "items": { "$ref": "#node" } }
      }
    }
  }
}
```

A reference and its sibling assertions all apply. Recursion may descend
through instance children. A cycle on the same value and schema location
during evaluation returns `ReferenceCycle`. The maximum structural schema
depth is 64. Evaluation permits 128 active calls and one million schema
visits per validation, returning `TooDeep` or `EvaluationLimit` on exhaustion.

Patterns compile once with [std.text.regex](../text/README.md#comparing-and-matching-text).
Use its supported syntax and semantics. Matching is unanchored by default.
Every matching property pattern applies in addition to an explicit
`properties` rule. `additionalProperties` applies only to unmatched keys.
Unicode general category escapes such as `\p{Letter}` are supported.
Unsupported regex constructs such as backreferences yield `InvalidPattern`.

### Evaluated children

`unevaluatedItems` and `unevaluatedProperties` apply last, independently
of keyword order. Successful adjacent subschemas contribute evaluated
children, including references, matching `contains` elements and all
passing `anyOf` branches. Failed branches and sibling subschemas do not
leak annotations into one another. Annotations are collected only when a
schema requests one of these checks.

### Offline meta-schemas and custom dialects

`std.json.schema_metas.documents()` supplies nine [official 2020-12
meta-schemas](LICENSE-json-schema) with static JSON sources. They can be
used to validate schemas as data, including recursive schema positions.

```silk
import std.json.schema { Schema, SchemaError }
import std.json.schema_metas
import std.mem.allocator { AllocRef }

fn meta(a: AllocRef) -> Result<Schema, SchemaError> {
  var docs = schema_metas.documents()
  var ref = "{\"$ref\":\"https://json-schema.org/draft/2020-12/schema\"}"
  return Schema.parseWithResources(a, ref, docs.resources[..])
}
```

A custom `$schema` may select an explicitly supplied resource by its absolute
retrieval URI or absolute `$id`. The resource must declare the 2020-12 dialect.
Its `$vocabulary` selects active keyword groups. Required unknown vocabularies
are rejected. Optional unknown vocabularies are ignored. A supported vocabulary
is enabled even if marked optional. Include any referenced official documents in
the supplied resources. The validator uses this declaration to select keywords.
To apply additional assertions in a custom meta-schema, validate the schema
document as data separately.

### String formats

`Schema.validate` treats format names as annotations by default.
Use `validateWithOptions` to check recognized formats on string instances.
Unknown format names remain annotations. A custom dialect that selects the
format assertion vocabulary forces checks and rejects unknown format names.

```silk
import std.json { JsonDoc }
import std.json.schema { Schema, SchemaError, ValidationOptions }
import std.mem.allocator { AllocRef }

fn checkFormats(a: AllocRef, schema: &Schema, doc: &JsonDoc) -> Result<bool, SchemaError> {
  var options: ValidationOptions = { .assertFormats = true }
  return schema.validateWithOptions(a, doc, options)
}
```

Use `std.json.schema_format.known(name)` and `check(a, name, value)` for
individual strings. Supported names include `date`, `time`, `date-time`,
`duration`, `email`, `idn-email`, `hostname`, `idn-hostname`, `ipv4`, `ipv6`,
`uri`, `uri-reference`, `iri`, `iri-reference`, `uri-template`, `uuid`,
`json-pointer`, `relative-json-pointer` and `regex`. Regex checks use
`std.text.regex.validate`, which also recognizes lookaround, named groups
and backreferences as syntax. Executable `pattern` and `patternProperties`
rules use the smaller matching subset. Hostnames use [IDNA2008](../text/IDNA.md).
No check looks up a host or fetches a resource.

### Limits and verification

See the [optional conformance runner](../../tools/json/README.md).
Earlier drafts and cross-draft references are outside this subset.
Numeric checks use exact decimals, including in `const`, `enum` and
`uniqueItems`. Uniqueness checks are pairwise. Use bounded
inputs and trusted schemas when validating potentially large documents.
