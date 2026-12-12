# JSON documents and validation

`JsonDoc.parse(alloc, bytes)` builds a dynamic tree. `doc.entries(id)` walks
object entries or array elements in linear time. Each entry has a borrowed
`key` and a `val` node ID. Array entries have empty keys. Scalars yield no
entries. `std.schema.json` reads or writes typed records directly. Use
`std.json.typed` for [typed access to an existing JSON or YAML tree](../yaml/README.md#typed-records).
`JsonDoc.fromString(alloc, text)` copies already decoded string bytes into
a single-node document.

## std.json.pointer

Use `pointer.resolve(alloc, &doc, "/services/0/name")` for an RFC 6901
JSON Pointer or `pointer.resolveFragment(alloc, &doc, "#/services/0/name")`
for a URI fragment. An empty pointer or `#` selects the root. Percent escapes
in a fragment are decoded before splitting, then each token is unescaped
once (`~1` for slash and `~0` for tilde). Array indices are unsigned decimal
with no leading zero except `0`. Duplicate matches in the same object return
`Ambiguous`. A returned node ID belongs to the original document.

## std.json.schema

```vel
import std.json { JsonDoc }
import std.json.schema { Schema }
import std.mem.allocator { AllocRef }

fn check(a: AllocRef, value: &JsonDoc) -> bool {
  rule := match Schema.parse(a, "{\"type\":\"integer\",\"minimum\":1}") {
    .Ok(v) => v, .Err(_) => { return false; },
  };
  return match rule.validate(a, value) { .Ok(v) => v, .Err(_) => false };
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
  `dependentSchemas`, `minProperties`, `maxProperties`
- `prefixItems`, `items`, `contains`, `minContains`, `maxContains`, `minItems`,
  `maxItems`, `uniqueItems`
- `pattern`, plus `minLength` and `maxLength` counting Unicode scalar values
- `minimum`, `maximum`, `exclusiveMinimum`, `exclusiveMaximum`, and
  `multipleOf` with a positive integral divisor representable as i64
- `$schema` for the 2020-12 dialect, root `$id`, `$defs`, `$ref`, `$anchor`,
  `$comment`, `title`,
  `description`, `default`, `examples`, `deprecated`, `readOnly`, `writeOnly`.
  Annotations do not change the instance.

### References and patterns

`Schema.parse` resolves local references up front, including those in inactive
branches. Targets must be schema locations. Use `#` or an empty reference for
the root, `#/$defs/name` for a JSON Pointer, or `#name` for an anchor. A
fragment can also follow the exact absolute URI declared in the root `$id`.
Anchors must be unique. External resources, nested IDs, relative URI
resolution and dynamic references are unsupported. The validator never
performs I/O.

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
Unsupported regex constructs such as Unicode property escapes yield
`InvalidPattern`.

Other dialects, formats and unevaluated keywords are outside this subset.
The numeric model is i64 and f64. Comparisons use the parsed numbers, so
decimal inputs can round. Uniqueness checks are pairwise. Use bounded
inputs and trusted schemas when validating potentially large documents.
