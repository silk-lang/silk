#!/bin/sh
# Both target builds use exactly the same source identity. Never derive
# published metadata from the user's checkout at runtime.
set -eu
cd "$(dirname "$0")/.."
test "$(git rev-parse --is-shallow-repository)" = false
count=$(git rev-list --count HEAD)
commit=$(git rev-parse HEAD)
hash=$(printf '%.12s' "$commit")
file=compiler/src/lang/release.silk
base=$(sed -n 's/^pub const VERSION: str = "\([0-9.]*\)-dev.0+local"$/\1/p' "$file")
test -n "$base"
version=$base-dev.$count+g$hash
if [ "$#" = 1 ]; then
  test "$1" = "$base"
  version=$base
fi
printf 'pub const VERSION: str = "%s"\npub const ID: str = "%s-%s"\npub const COMMIT: str = "%s"\n' \
  "$version" "$count" "$hash" "$commit" > "$file"
printf '%s\n' "$version"
