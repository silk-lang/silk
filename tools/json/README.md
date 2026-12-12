# JSON Schema validation suite

The optional Vel runner reads files from the official
[JSON Schema Test Suite](https://github.com/json-schema-org/JSON-Schema-Test-Suite/tree/c03f61e290a7f2d36f31ec16d2570c391c594797/validation).
It selects draft 2020-12 groups by their compatibility ranges, supplies
`externalSchemas` offline, and enables format assertions only for groups
tagged `format-assertion`. When fixtures declare custom vocabularies,
it also supplies the nine official 2020-12 meta-schemas. Each schema is compiled once. The runner counts
failed assertions and counts every instance blocked by a rejected schema.
Either condition makes the exit status nonzero.

Run from the Vel repository root on Linux with `vel` on PATH. The last line
runs all top-level suites. At the pinned revision, 447 applicable groups
exercise 2,153 instances and 25 external resources.

```sh
work=$(mktemp -d)
git clone https://github.com/json-schema-org/JSON-Schema-Test-Suite.git "$work/suite"
git -C "$work/suite" checkout --detach c03f61e290a7f2d36f31ec16d2570c391c594797
vel --stdlib "$PWD/stdlib" --root "$PWD/tools" -o "$work/schema" tools/json/schema.vel
tests="$work/suite/validation/tests"
"$work/schema" "$tests"/*.json
```

For targeted checks, pass individual files or globs. These optional suites
cover arbitrary-size numbers, legacy dependencies, dynamic references,
Unicode patterns, format assertion vocabularies and leap seconds. They add
177 instances in 47 groups
and two external resources.

```sh
"$work/schema" "$tests/optional/bignum.json" "$tests/optional/float-overflow.json" \
  "$tests/optional/dynamicRef.json" "$tests/optional/ecmascript-regex.json" \
  "$tests/optional/non-bmp-regex.json" "$tests/optional/format-time.json" \
  "$tests/optional/format-assertion.json" "$tests/optional/dependencies-compatibility.json"
```

The remaining optional suites include historical dialects, references into
non-schema locations, and regular expression syntax beyond the subset in
[std.text.regex](../../stdlib/text/README.md#comparing-and-matching-text).
See [std.json.schema](../../stdlib/json/README.md) for supported keywords.
