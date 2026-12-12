# Optimized direct backend regression probe

Run [nested_result.vel](nested_result.vel) from the repository root on Linux x86-64. It checks two standard library operations that return `Result<Option<u8>, E>`. The program expects an empty input stream.

```sh
vel --stdlib "$PWD/stdlib" --root tools/stdlib --backend=direct -O3 \
  -o /tmp/vel-nested-result tools/stdlib/nested_result.vel
/tmp/vel-nested-result </dev/null
echo "$?"
```

A correct build exits 0. Bit 1 means the first insertion into an empty map failed to return `Ok(None)`. Bit 2 means reading at EOF failed to return `Ok(None)`. On both pinned Vel `72-275ca8f85268` and the compiler built from `77b8c5d` the two operations succeeded but the inner options were incorrectly read as `Some`.

| Backend | -O0 | -O1 | -O2 | -O3 |
| --- | ---: | ---: | ---: | ---: |
| direct | 0 | 3 | 3 | 3 |
| LLVM | 0 | 0 | 0 | 0 |

The probe is separate from the regular suite so it can be run with the affected compiler. Until the backend handles this return layout reliably, use LLVM or direct `-O0` for these calls. When optimized direct builds are required, use [a map lookup before insertion](../../stdlib/collections/) or [a one-byte buffer](../../stdlib/io/). Both workarounds passed checks with all 256 byte values.
