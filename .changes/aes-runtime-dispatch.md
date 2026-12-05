---
bump: minor
---

Use AES-NI and PCLMULQDQ in `silk.crypto.aes` when the x86-64 machine has them, and let `AesGcm.seal` and `AesGcm.open` take any nonzero nonce length and tags of 4, 8 or 12 to 15 bytes.
