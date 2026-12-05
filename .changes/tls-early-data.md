---
bump: minor
---

Let `silk.tls` clients send and servers accept TLS 1.3 0-RTT early data.

## Migration

- Set the new required `earlyData` field of `Resumption.Enabled`; empty bytes send no early data.
- Set the new required `maxEarlyData` field of `TicketPolicy.Issue`; zero lets no ticket carry early data.
- Set `rejectedEarlyDataBytes` where you build `ServerLimits` field by field, or start from `ServerLimits.defaults()`.
