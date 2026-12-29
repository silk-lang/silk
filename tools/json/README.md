# JSON tools

## Benchmark

`bench.silk` prints how many gigabytes a second `std.json` parses, parses and
walks, and writes of each file given: the fastest of fifteen samples, with
memory of its own for every document. LLVM makes the fastest code. The direct
backend, which is the default, parses at two thirds to three quarters of that
speed, and writes at three quarters or more.

```sh
silk --stdlib "$PWD/stdlib" --root "$PWD/tools" --backend=llvm -O3 -o build/json-bench tools/json/bench.silk
build/json-bench twitter.json citm_catalog.json
```

The usual files are in the `data` folder of
[nativejson-benchmark](https://github.com/miloyip/nativejson-benchmark) and in
[simdjson-data](https://github.com/simdjson/simdjson-data).

## JSON Schema validation suite

The optional Silk runner reads files from the official
[JSON Schema Test Suite](https://github.com/json-schema-org/JSON-Schema-Test-Suite/tree/c03f61e290a7f2d36f31ec16d2570c391c594797/validation).
It selects draft 2020-12 groups by their compatibility ranges, supplies
`externalSchemas` offline, and enables format assertions for groups
tagged `format-assertion`. When fixtures declare custom vocabularies,
it also supplies the nine official 2020-12 meta-schemas. Each schema is compiled once. The runner counts
failed assertions and counts every instance blocked by a rejected schema.
Either condition makes the exit status nonzero.

Run from the Silk repository root on Linux with `silk` on PATH. The last line
runs all top-level suites. At the pinned revision, 447 applicable groups
exercise 2,153 instances and 25 external resources.

```sh
work=$(mktemp -d)
git clone https://github.com/json-schema-org/JSON-Schema-Test-Suite.git "$work/suite"
git -C "$work/suite" checkout --detach c03f61e290a7f2d36f31ec16d2570c391c594797
silk --stdlib "$PWD/stdlib" --root "$PWD/tools" -o "$work/schema" tools/json/schema.silk
tests="$work/suite/validation/tests"
"$work/schema" "$tests"/*.json
```

For targeted checks, pass individual files or globs. These optional suites
cover arbitrary-size numbers, legacy dependencies, dynamic references,
Unicode patterns, format assertion vocabularies and leap seconds. They add
189 instances in 53 groups and two external resources.

```sh
"$work/schema" "$tests/optional/bignum.json" "$tests/optional/float-overflow.json" \
  "$tests/optional/dynamicRef.json" "$tests/optional/ecmascript-regex.json" \
  "$tests/optional/non-bmp-regex.json" "$tests/optional/format-time.json" \
  "$tests/optional/format-assertion.json" "$tests/optional/dependencies-compatibility.json" \
  "$tests/optional/format-regex.json"
```

Passing both `"$tests"/*.json` and `"$tests/optional"/*.json` on the pinned
revision exercises 2,364 applicable instances. Of these, 2,349 pass. Fifteen
are blocked by rejected schemas, and this combined run exits nonzero.

- `cross-draft.json` has two instances that require draft 7 or 2019-09.
- `non-schemas.json` has thirteen instances using unknown keywords or
  references into non-schema locations. The suite identifies such reference
  targets as undefined under section 9.4.2. Silk resolves only recognized
  schema positions.

See [std.json.schema](../../stdlib/json/README.md) for supported keywords.
