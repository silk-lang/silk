---
bump: patch
---

Replace the background `silk check` server with content-hashed check snapshots, write-once generation-leased delta semantic caches, unified erasure discovery closure, and lower check-mode memory usage.

## Migration

Remove `--no-server` from `silk check` invocations, and remove any match arms or references to `BuildEvent.ServerStarted` and `BuildEvent.ServerAnswered` in code importing `silk.build.events`.
