---
bump: minor
---

Suppress warnings and lazily check immutable external dependencies, share immutable dependency caches across workspaces, add `SILK_CACHE_VERIFY=1` cache verification, and optimize direct Mach-O linking with `SILKMCH4` incremental patching.

## Migration

Add the required `external` boolean field to every `[[packages]]` entry in compilation request TOML/JSON files and `silk.build.request::Package` struct literals (`false` for the root package, local path dependencies, and local overrides; `true` for immutable git checkouts, fetched archives, and transitive paths inside them).
