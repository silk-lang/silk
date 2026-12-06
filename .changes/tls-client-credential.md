---
bump: minor
---

Let `silk.tls.client` present a client certificate, and add `SigningKey` to `silk.tls.signature` for signing with ECDSA, Ed25519 and RSA keys on both sides.

## Migration

- Pass a `ClientCredential` to `Client.make`; `ClientCredential.None` keeps the previous behavior.
- Set `credentialCertificates` and `credentialBytes` where you build `ClientLimits` field by field, or start from `ClientLimits.defaults()`.
- Pass a `SigningKey` to `Server.make` instead of the removed `ServerKey`, and match `ServerError.Signing` instead of `ServerError.RsaSignature`.
- Import `CertificateDer` from `silk.tls.certificate`.
