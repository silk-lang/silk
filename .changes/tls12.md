---
bump: minor
---

Support TLS 1.2 next to TLS 1.3 in `silk.tls`, as a client and as a server, with the new `silk.tls.prf` module.

## Migration

- Set the new required `versions` field of `ClientConfig` and `ServerConfig`, and `tlsVersions` of `RouteSettings` in `silk.http.exchange` and of `Options` in `silk.http.exchange_native`; `VersionPolicy.defaults()` from `silk.tls.record` allows both versions, and `VersionPolicy.tls13()` keeps the previous behavior.
- Write `SigningKey.Rsa` instead of `SigningKey.RsaPss`.
