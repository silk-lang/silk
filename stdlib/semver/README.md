# Semantic versions and requirements

`std.semver` parses strict SemVer 2.0.0, npm ranges and Cargo requirements. The parser borrows the input. Preserve the source while using the version or range. Validation and matching allocate no storage, and each match scans the requirement again.

```silk
import std.semver { Version, VersionRange, SemverError }

fn select(versions: &[Version]) -> Result<Option<usize>, SemverError> {
  var range = try VersionRange.parseNpm("^1.3.0 || 2.0 - 2.4")
  return .Ok(range.bestMatch(versions))
}
```

- `Version.parse` requires all three numbers, each fitting in u64, with optional prerelease and build identifiers. Errors report a reason and a byte offset. Numeric prerelease identifiers can exceed machine integer limits.
- `Version.make` builds a release from three numbers. `nextMajor`, `nextMinor` and `nextPatch` promote a prerelease at the corresponding boundary and return None on overflow. `appendTo` writes into a ByteBuf.
- `comparePrecedence` ignores build metadata. `compare` adds a deterministic tie break on build identifiers. `bestMatch` returns the first index of the highest matching version by this total order.
- npm treats a bare full version as exact. Use spaces for conjunction, `||` for alternatives and a spaced hyphen for inclusive ranges. Empty text and `*` allow any release. A leading `v` is accepted on npm operands.
- Cargo treats a bare version as a caret requirement. Use commas for conjunction, with up to 32 comparators. Both syntaxes support `^`, `~`, partial versions and wildcards.
- `matches` excludes prereleases unless a comparator in the matching alternative names a prerelease with the same three numbers. `matchesIncludingPrerelease` removes this additional restriction while retaining each comparator's bounds.

Adapted from [the original Silk semver](https://github.com/silk-lang/silk/tree/2a50c925b/stdlib/silk/semver) under the [MIT license](LICENSE-silk).
