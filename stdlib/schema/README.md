# Typed schemas

Use `Schema.Struct<T>` to give a Silk struct wire names and validation rules. Each
key names a field of `T`. Leave out fields that need no special handling.

See [HTTP servers and shared contracts](../../examples/http/README.md) for request decoding and response validation. To generate JSON Schema from a record, import `std.schema.json_schema` and call `exportSchema(allocator, schema)`. The returned byte buffer owns the document. Byte lengths and custom checks remain runtime constraints.

## Decode and validate JSON

Suppose your service reads `{"service":"gateway","port":8443,"enabled":true}`.
You want to call the first field `name` in Silk and reject ports below 1024.

**1. Define the data and its rules.** Save this block as `service.silk`.
The struct describes what Silk stores. The schema describes which values
you accept and how the JSON keys map to the fields.

```silk
import std.schema as Schema
import std.schema.json as Json
import std.io

struct Service<'a> {
  pub name: str<'a>,
  pub port: u16,
  pub retries: Option<u8>,
  pub enabled: bool,
}

const LabelSchema = Schema.String |> Schema.lengthBetween(2, 32)
const PortSchema = Schema.Int |> Schema.between(1, 65535)

const ServiceSchema = Schema.Struct<Service>({
  .name = LabelSchema |> Schema.fromKey("service"),
  .port = PortSchema |> Schema.atLeast(1024),
  .retries = Schema.Int |> Schema.atMost(5),
})

fn check(service: &Service) -> Result<bool, Schema.ValidationError> {
  return Schema.validate(ServiceSchema, service)
}
```

The port must be between 1024 and 65535, inclusive. `PortSchema` itself still
accepts 443. Each refinement returns a new rule, and repeated bounds keep
the tightest range. A missing `retries` value passes. A present value must
be at most 5. The codec still reads and writes `enabled` under its own name.

**2. Read the input and handle errors.** Append this function to the same file.
`decodeWithSchema` parses the JSON and checks the result in one call. Use
the destination only after success. Keep the input alive while using strings
borrowed from it.

```silk
fn main() -> i32 {
  var input: str = "{\"service\":\"gateway\",\"port\":8443,\"enabled\":true}"
  var service: Service = {}
  match Json.decodeWithSchema(ServiceSchema, input, &mut service) {
    .Ok(_) => {},
    .Err(err) => {
      match err {
        .ValidationFailed(issue) => {
          match issue {
            .BelowMin { .. } => { io.println("Port must be at least 1024") },
            _ => { io.println("Invalid service settings") },
          }
        },
        _ => { io.println("Could not decode the JSON") },
      }
      return 1
    },
  }

  var buffer: [256]u8 = {}
  var n = match Json.encodeWithSchemaInto(ServiceSchema, &service, buffer[..]) {
    .Ok(count) => count,
    .Err(_) => { return 2 },
  }
  io.println(buffer[..n])
  return 0
}
```

**3. Run the program.** With `silk` on your path, run these commands in
the directory containing `service.silk`.

```sh
silk -o service service.silk
./service
```

The encoder validates the value again and writes into your buffer. Only
the first `n` bytes belong to the JSON. The output uses the same alias and
writes the missing optional field as `null`.

```json
{"service":"gateway","port":8443,"retries":null,"enabled":true}
```

Try changing `8443` to `80` in the input. The program prints
`Port must be at least 1024` and exits before encoding. If you already have
a `Service` in memory, call `check(&service)` from the first block to apply
the same rules without parsing JSON.

## Rules

| Start with | Applies to | Refinements |
| --- | --- | --- |
| `Schema.String` | `str`, measured in bytes | `minLength(n)`, `maxLength(n)`, `lengthBetween(min, max)` |
| `Schema.Int` | Integer fields, with inclusive `i64` bounds | `atLeast(n)`, `atMost(n)`, `between(min, max)` |
| `Schema.Boolean` | `bool` | Common refinements below |
| `Schema.Any` | Any field, including nested records | Common refinements below |

- Integer bounds are `i64`. Values outside that range compare without wrapping.
  When the actual value cannot fit in the usual error payload, the error is
  a `Custom` issue naming the field.
- `Schema.fromKey("service")` sets the name used for both reading and writing.
  Validation errors use the Silk field name.
- `Schema.required()` rejects `None` and empty strings with `MissingRequired`.
  For a string that may be absent but must have content when present, use
  `Schema.String |> Schema.minLength(1)`. Codecs decide how to handle missing keys
  for nonoptional fields.
- An `Option<T>` takes the rule for its payload. For instance,
  `Schema.Int |> Schema.required()` requires `Some` on an optional integer.

`Schema.validate` returns `.Ok(true)` or the first error in struct declaration
order. Rules apply to the top-level fields. Use the same constant with
[JSON](../../examples/json_schema/), [YAML](../yaml/README.md),
[TOML](toml.silk) or [MessagePack](msgpack.silk).

## Custom checks

A filter answers yes or no. A check returns `.None` on success or
`.Some(error)` with a reason. Both borrow the value, so a rule can compare
several fields without copying the whole struct.

```silk
const PublicServiceSchema = ServiceSchema
|> Schema.filter(|s| s.name != "admin", "Reserved service name")
|> Schema.check(|s| {
  if (!s.enabled && Type.isVariant(&s.retries, .Some)) {
    return .Some(Schema.fieldIssue("retries", "Remove retries on disabled services"))
  }
  return .None
})
```

Use `Schema.issue("...")` for a general error or `Schema.fieldIssue("...", "...")`
for a field. Both produce `ValidationError.Custom`. The messages and field
names are static strings. Pass a named function or a noncapturing closure.
Define pipelines as module-level constants.

`PublicServiceSchema` works anywhere the original `ServiceSchema` does,
including `Schema.validate` and the format-specific schema functions.
Built-in field validation runs first in `Schema.validate`, then the custom
checks in declaration order. The first failure stops validation.
The original `ServiceSchema` keeps its own rules.

## Transformations

A codec has two directions. For example, the following schema reads
a string and produces a Silk enum. It writes the enum back as a string.

```silk
import std.schema as Schema

enum Mode { On, Off }

const ModeSchema = Schema.transform<str, Mode>({
  .decode = |s| {
    if (s == "on") return .Ok(.On)
    if (s == "off") return .Ok(.Off)
    return .Err(Schema.issue("Expected on or off"))
  },
  .encode = |mode| .Ok(mode == .On ? "on" : "off"),
})

const SwitchSchema = Schema.scalar<str>(Schema.String |> Schema.minLength(1))
|> Schema.compose(ModeSchema)
|> Schema.filter(|mode| *mode == .On, "Switch must be on")
|> Schema.optional()
```

- `SwitchSchema.decode(.Some("on"))` returns `.Ok(.Some(.On))`.
- `SwitchSchema.encode(.Some(.Off))` fails the filter before converting the enum.
- `.None` passes through in both directions without running the inner codec.

Start with `Schema.value<T>()` for any Silk type, or
`Schema.scalar<u16>(PortSchema)` to reuse a field rule outside a struct.
A `Schema.Struct` is also a codec. Use `.decode(input)` and `.encode(value)`
on any codec. Both return a `Result` with `Schema.ValidationError`.
Use `Schema.compose(next)` when one codec's output is the next one's input.
The compiler checks this connection. Decoding goes left to right and encoding
goes right to left. Checks run on the same representation in both directions.

The keyed entries in `Schema.Struct` take field rules. For a field that changes
type, define distinct wire and application structs. Read the wire struct with
the format-specific decoder and call the application codec's `.decode` on it.
In the transformation, use `try ModeSchema.decode(wire.mode)` to reuse a
nested codec. Reverse the steps for writing. This keeps aliases, storage
lifetimes and ownership explicit.

## Cost and compatibility

The compiler folds built-in field rules into one row per listed field and
adds a four-byte index entry per struct field. Lookup takes constant time.
Validation, composition and optional handling allocate no heap memory.
Your own callbacks control any allocation they need.

Custom checks at each stage share one ordered slice. Adding a filter does
not create another generic type. Each call to `filter` or `check` copies the
previous slice at compile time so the original stays reusable. For a long
list use `Schema.checks` to provide all the checks in one pass.

```silk
const RetrySchema = Schema.value<u8>() |> Schema.checks({
  .Filter { .accepts = |n| *n <= 5, .error = Schema.issue("Too many retries") },
  .Filter { .accepts = |n| *n != 1, .error = Schema.issue("Use zero or at least two") },
})
```

Each `compose` or `optional` adds a typed step. Keep related predicates at
one stage. A new step is useful when the representation changes.

The original `builder`, `field` and `build` functions still produce
`Schema<T>` and use the same index. Code reading raw rows now uses
`schema.plan.rows`. Exhaustive matches on `ValidationError` need a `Custom` arm.
To migrate a field, replace `{ .hasMinInt = true, .minInt = 1, .alias = "listen" }`
with `Schema.Int |> Schema.atLeast(1) |> Schema.fromKey("listen")`.
`Schema.Struct` also rejects aliases that shadow unrenamed fields.
