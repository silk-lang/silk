# JSON documents and validation

`JsonDoc.parse(alloc, bytes)` builds a dynamic tree. `doc.entries(id)` walks
object entries or array elements in linear time. Each entry has a borrowed
`key` and a `val` node ID. Array entries have empty keys. Scalars yield no
entries. `std.schema.json` provides typed record encoding and decoding.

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
Validation uses scratch memory for duplicate key detection.

Supported draft 2020-12 keywords include the following.

- `type`, `const`, `enum`, boolean schemas, `allOf`, `anyOf`, `oneOf`, `not`,
  `if`, `then`, `else`
- `properties`, `additionalProperties`, `required`, `dependentRequired`,
  `dependentSchemas`, `minProperties`, `maxProperties`
- `prefixItems`, `items`, `contains`, `minContains`, `maxContains`, `minItems`,
  `maxItems`, `uniqueItems`
- `minLength` and `maxLength` counting Unicode scalar values
- `minimum`, `maximum`, `exclusiveMinimum`, `exclusiveMaximum`, and
  `multipleOf` with a positive integral divisor representable as i64
- `$schema` for the 2020-12 dialect, `$defs`, `$comment`, `title`,
  `description`, `default`, `examples`, `deprecated`, `readOnly`, `writeOnly`.
  Annotations do not change the instance.

Other dialects, references, regex keywords, formats and unevaluated keywords
are outside this subset. The numeric model is i64 and f64. Comparisons use
the parsed numbers, so decimal inputs can round. The schema depth limit is 64.
Uniqueness checks are pairwise. Use bounded inputs and trusted schemas when
validating potentially large documents.
