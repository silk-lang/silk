---
bump: minor
---

Let `silk.tls.server` request and validate client certificates, and add `silk.tls.signature`, which checks TLS 1.3 CertificateVerify signatures.

## Migration

- Set the new required `ServerConfig.clientAuth` field; `ClientAuth.Off` keeps the previous behavior.
- Set `clientCertificates`, `clientCertificateBytes`, `clientTrust` and `clientValidation` where you build `ServerLimits` field by field, or start from `ServerLimits.defaults()`.
- Pass a `CertificatePurpose` (`CertificatePurpose.ServerAuth` for a server's chain) to `CertificatePath.validate`.
- Call `CertificateProfile.checkPurpose` after `CertificateProfile.inspect` where you relied on `inspect` to check ExtendedKeyUsage.
- Write `CertificateRole.Leaf` instead of `CertificateRole.ServerLeaf`.
- Match a `SignatureFailure` in `TlsError.CertificateVerify` instead of the removed `CertificateVerifyFailure`.
