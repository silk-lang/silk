---
bump: minor
---

Let `silk.tls` resume TLS 1.3 sessions from stateless session tickets.

## Migration

- Set the new required `ClientConfig.resumption` field; `Resumption.Disabled` keeps the previous behavior.
- Set the new required `ServerConfig.tickets` field; `TicketPolicy.Off` keeps the previous behavior.
