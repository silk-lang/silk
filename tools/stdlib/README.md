# Optimized direct backend regression probe

Run [nested_result.vel](nested_result.vel) from the repository root on Linux x86-64. It checks two standard library operations that return `Result<Option<u8>, E>`. The program expects an empty input stream.

```sh
for opt in 0 1 2 3; do
  vel --stdlib "$PWD/stdlib" --root tools/stdlib --backend=direct "-O$opt" \
    -o /tmp/vel-nested-result tools/stdlib/nested_result.vel || exit 1
  /tmp/vel-nested-result </dev/null
  echo "-O$opt exit $?"
done
```

A successful run exits 0. Exit code 1 means the first insertion into an empty map failed to return `Ok(None)`. Code 2 means reading at EOF failed to return `Ok(None)`. Code 3 means both checks failed.

On Linux x86-64, Vel `383-280c6d91fe3f` passed at every optimization level. Earlier builds `72-275ca8f85268` and `77b8c5d` returned 3 at `-O1` through `-O3` because both inner options were read as `Some`. Keep stdin empty when comparing builds so the EOF check is reproducible.
