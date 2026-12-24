# Authenticated encryption, signatures and key agreement

Import `std.crypto.openssl` and link with `-lcrypto`. This optional module uses OpenSSL 3 through EVP on native Linux and macOS. Supply a library search path if OpenSSL 3 lives outside the default locations. The process's default OpenSSL library context and provider policy apply. An unavailable algorithm returns an error. Importing the other [crypto modules](../) does not require OpenSSL.

## Seal and open a message

```silk
import std.crypto.openssl
import std.random
import std.text

fn main() -> i32 {
  var key: [32]u8 = {}
  match random.fillBytes(key[..]) {
    .Ok(_) => {},
    .Err(_) => { return 1 },
  }
  var packet: [64]u8 = {}
  var n = match openssl.seal(.Aes256Gcm, key[..], "example.v1", "hello", packet[..]) {
    .Ok(size) => size,
    .Err(_) => { return 2 },
  }
  var plain: [32]u8 = {}
  var m = match openssl.open(.Aes256Gcm, key[..], "example.v1", packet[..n], plain[..]) {
    .Ok(size) => size,
    .Err(_) => { return 3 },
  }
  return text.eq(plain[..m], "hello") ? 0 : 4
}
```

Choose the cipher and key out of band. AES-128-GCM, AES-192-GCM, AES-256-GCM and ChaCha20-Poly1305 require 16, 24, 32 and 32 key bytes respectively. Generate independent random keys for distinct algorithms and protocols. The receiver must supply the same associated data (AAD). AAD is authenticated and remains outside the packet. Include any unencrypted context fields your protocol needs to bind.

`seal` gets a random 12-byte nonce from the OS and writes the nonce, ciphertext and full 16-byte tag, in that order. Reserve plaintext length plus `openssl.OVERHEAD` (28 bytes). Random nonces have a collision risk. Rotate keys well before 2³² messages across all senders and sooner if your protocol requires it. This API has no built-in message counter or replay protection.

For protocols that already manage nonce uniqueness, `sealWithNonce(cipher, key, nonce, aad, plaintext, out)` and `openWithNonce(cipher, key, nonce, aad, sealed, out)` take the 12-byte nonce separately. The wire format is ciphertext followed by the full tag. **Never reuse a nonce under the same key.** Keep generated and caller-managed nonce schemes on separate keys.

All operations are one-shot and use separate input and output buffers. On success use only the returned prefix length. On failure the output is unchanged. Decryption stages bytes in an internal OpenSSL allocation and copies them out only after successful tag verification. The staging buffer is cleared and freed on all paths. The caller retains responsibility for keys and any plaintext in caller-owned memory.

The maximum plaintext and AAD lengths are each 2,147,483,615 bytes. Apply a smaller application limit before processing packets from untrusted sources. Each operation allocates plaintext length plus 32 bytes of private scratch space in addition to the provider context.

## Raw keys

Use `std.random.fillBytes` for independent random secrets of the required length. Keep them private. The caller owns the secret and output buffers. Use separate buffers and check every result.

| Algorithm | Secret bytes | Public bytes | Operation and output length |
| --- | ---: | ---: | --- |
| `EdDsa.Ed25519` | 32 | 32 | `sign(algorithm, seed, message, out)` writes 64 bytes |
| `EdDsa.Ed448` | 57 | 57 | `sign(algorithm, seed, message, out)` writes 114 bytes |
| `KeyAgreement.X25519` | 32 | 32 | `agree(algorithm, secret, peerPublic, out)` writes 32 bytes |
| `KeyAgreement.X448` | 56 | 56 | `agree(algorithm, secret, peerPublic, out)` writes 56 bytes |

For each algorithm, `algorithm.keyLength()` gives the secret length and `algorithm.publicKey(secret, out)` derives its public key. EdDSA takes a raw RFC 8032 seed and signs the original message with empty context. Keep signing and agreement keys separate.

`agree` rejects an all-zero result and clears its temporary shared secret on drop. The result is raw key material. Authenticate the peer separately and follow your protocol's key schedule, including public keys and transcript binding. See [HKDF](../hkdf.silk) and use [TLS](../../tls/) for a complete transport protocol.

## Verify signatures

Accept **only** `.Ok(true)`. Both `.Ok(false)` and `.Err(...)` must reject the message. Pass the original message bytes. OpenSSL applies the selected signature scheme's hash internally.

| Operation | Public key | Signature |
|---|---|---|
| `verify(.Ed25519, key, message, signature)` | 32 raw bytes | 64 bytes, pure Ed25519 |
| `verify(.Ed448, key, message, signature)` | 57 raw bytes | 114 bytes, pure Ed448 with empty context |
| `verifySpki(.EcdsaP256Sha256, key, message, signature)` | DER SubjectPublicKeyInfo for P-256 | DER ECDSA with SHA-256 |
| `verifySpki(.RsaPssSha256, key, message, signature)` | DER SubjectPublicKeyInfo for RSA, 2048–8192 bits | RSA-PSS with SHA-256, MGF1-SHA256 and exactly 32 salt bytes |

Use trusted, valid public keys provisioned independently of the signed message. These functions do not establish trust, validate certificates, perform key enrollment or load private keys. The SPKI reader checks OpenSSL public-key validity, enforces an algorithm match, accepts at most 4,096 encoded bytes and rejects trailing data.

## Test

From the repository root with Silk and OpenSSL 3 available, run the isolated suite below. The tests use NIST AES-GCM, RFC 8439, RFC 7748, RFC 8032, RFC 6979 and RSA-PSS fixtures, plus tamper and capacity checks.

```sh
silk test --stdlib "$PWD/stdlib" --root "$PWD/stdlib" --include-stdlib-tests -lcrypto stdlib/crypto/openssl/tests.silk
```
