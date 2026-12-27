# Plan 5.20 to 5.22: Encryption safe against quantum computers

Roadmap items [5.20](../phase-5-co-authoring.md#5-20) (HTTPS), [5.21](../phase-5-co-authoring.md#5-21) (shared folders) and
[5.22](../phase-5-co-authoring.md#5-22) (plugin signatures). Inventory of 2026-12-26.

**State:** nothing built. 5.20 can start; 5.21 and 5.22 wait.

## Why, and what first

A large quantum computer could break the key exchanges and signatures in use today (X25519, P-256, P-384, Ed25519, RSA). None exists.

- **Key exchanges come first:** traffic recorded today could be decrypted then.
- **Signatures can wait:** forging one takes a quantum computer at that moment; an old signature gives nothing away.
- **Ciphers and hashes stay:** 256-bit keys and hashes are taken to be safe.

New exchanges are always **hybrid**: ML-KEM (FIPS 203) together with X25519, so that both have to be broken.

## Inventory

| Where | Today | Can it be upgraded now? | Item |
| --- | --- | --- | --- |
| HTTPS of the parts server and the project server (`openecraft-auth` `tls`) | `rustls` 0.23 with `ring` | **Yes**, with the backend `aws-lc-rs` | 5.20 |
| HTTPS of the editor, the parts manager and the command line (`openecraft-client` `pinned`, `ehttp`) | `rustls` 0.23 with `ring` | **Yes**, the same; it takes effect where the other server supports it | 5.20 |
| Sign-in through a directory (LDAPS, `ldap3`) | `rustls` with `ring` | **Yes**, `ldap3` has a feature for `aws-lc-rs`; it takes effect where the directory supports it | 5.20 |
| HTTPS of the web pages | The browser, with our server or the proxy before it | The browser decides; our servers with 5.20, a proxy by its own settings | 5.20 |
| Connection of a shared folder and of one computer (`store::share::wire`) | Noise with X25519 | **No**: no released `snow` has ML-KEM | 5.21 |
| Device keys of shared folders | X25519 | **No**, with the handshake above | 5.21 |
| Plugin signatures (`openecraft-plugin-trust`) | Ed25519 | **Not yet**: `ml-dsa` 0.1.3 says that it was never audited | 5.22 |
| Certificates of the servers | ECDSA or RSA | Not yet: public authorities do not issue others; a signature, so it can wait | after 5.22 |
| Tokens of Cloudflare Access | RSA, checked by us | Not ours: Cloudflare signs them | – |
| Passwords, fingerprints, file hashes (Argon2, SHA-256, BLAKE3), ChaCha20-Poly1305 | – | Nothing to do | – |

## 5.20: HTTPS

Tried with `rustls` 0.23.49 and `aws-lc-rs` 1.20.0 on Linux, client and server in one program:

| Server | Client | Key exchange agreed on |
| --- | --- | --- |
| `aws-lc-rs` | `aws-lc-rs` | **X25519MLKEM768** |
| `aws-lc-rs` | `ring` (a program of today) | P-384 |
| `ring` (a server of today) | `aws-lc-rs` | P-384 |
| `ring` | `ring` (today) | P-384 |

So old and new programs keep working together and nobody has to update at the same time. From 0.23.48 on `rustls` prefers
the hybrid exchange with `aws-lc-rs`, and it marks the backend `ring` as deprecated.

To settle: `aws-lc-rs` is C and assembly code and was only built on Linux here. Windows, macOS (both processors), the Docker images
and the size of the programs are open. `ehttp` brings `ureq` with `ring`, and `ring` checks the tokens of Cloudflare Access, so
`ring` may stay beside it at first.

## 5.21: Shared folders

- The maintainer of `snow` plans ML-KEM for 0.11 after the specification
  [NoiseMLKEM](https://github.com/noiseprotocol/noise_update/blob/main/NoiseMLKEM.md) (2026-12-20,
  [pull request 210](https://github.com/mcginty/snow/pull/210)). That text is new (December 2026) and may still change.
- It changes the patterns: a message may not hold `se` of the initiator or `es` of the responder, so today's `XX` becomes another
  pattern with more messages. The properties of the [trial](0-15-noise-trial.md) have to be checked again, and the limits on
  the handshake (its lengths and its deadline).
- When 0.11 is out, a trial first: audit of the ML-KEM code, the web targets, keys overwritten, speed.
- Until then the key of the session file, 256 random bits that are never sent, protects recorded traffic from
  whoever could not read the share.
- **Not** ML-KEM added to `snow` 0.10 by ourselves: that would again be a construction of our own.
- **Not** `clatter`, which has it today: it never had an outside audit (its README says so, and none is announced as of 2026-12-26), it is
  a small project, and versions before 2.2.0 had a serious flaw in handshakes with ML-KEM and a pre-shared key, the kind needed here
  ([GHSA-253q-9q78-63x4](https://github.com/jmlepisto/clatter/security)). Looked at again if it is audited before `snow` 0.11 comes.

## 5.22: Plugin signatures

An ML-DSA (FIPS 204) signature beside the Ed25519 one, both checked. `ml-dsa` 0.1.3 builds in pure Rust but was never audited
and had a timing flaw before 0.1.0 (RUSTSEC-2025-0144).
