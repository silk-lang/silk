---
bump: minor
---

Let `silk.tls` resume TLS 1.2 sessions from session tickets.

## Migration

`Session.decode` refuses sessions that an earlier version encoded; discard stored sessions and store the ones `Client.takeSession` returns again.
