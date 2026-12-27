# Trial 0.15: The connection of a shared folder on the Noise Protocol Framework

Roadmap item [0.15](../phase-0-decisions.md#0-15), [ADR 0008](../../adr/0008-network-share-collaboration.md),
[the security of the connections](../../architecture/collaboration.md#security-of-the-connections). Trial of 2026-12-26 on
`master` at `92eb6a2`. The contributor proposed to move the connection from the project's own construction (`store::share::wire`) to
Noise, for reviewability; no hole was found in today's code.

**Chosen by the contributor on 2026-12-26, agreed by the maintainer on 2026-12-27: A, with keys overwritten**
([#1857](https://github.com/nilres/OpenECraft/pull/1857)). The maintainer of `snow` had written that change already, on a branch without a
release; the project carries that commit in `vendor/snow` until a release has it. The connection is built
([ADR 0008](../../adr/0008-network-share-collaboration.md#review-2026-12-26-noise)). "Today" below is the connection before it.

## Result

The move works with the library `snow` 0.10.3, but **one property of today would be lost: `snow` does not overwrite keys in
memory** when a connection ends. Everything else asked for holds. No Noise library for Rust that was looked at overwrites all
of its keys. The trial therefore stops here for a decision.

**To decide:**

| | Choice | For | Against |
| --- | --- | --- | --- |
| **A** (recommended) | `snow` 0.10.3, and the docs say that keys are not overwritten | The only one with an outside audit; the most used; builds for every target; faster for long messages | Keys of ended connections stay in the program's memory until it is used again |
| B | `clatter` 2.3.0 | Overwrites the keys of a connection | No audit, and its README says so and points to `snow` for ordinary use; keeps a copy of the session key too |
| C | Keep today's construction until `snow` overwrites its keys, or offer that change to `snow` | Loses nothing | The connection stays the project's own construction; the wait has no date |

Why A: who can read the memory of the program (its user, an administrator, a crash dump, the swap file) can mostly read the
project and the device key file as well, and today's overwriting is incomplete already ([below](#keys-in-memory)).

## The library

| | `snow` 0.10.3 | `clatter` 2.3.0 | `noise-protocol` 0.2.1 with `noise-rust-crypto` 0.6.2 |
| --- | --- | --- | --- |
| Licence | Apache-2.0 OR MIT | MIT | Unlicense |
| Last release | 2026-12-01 | 2026-08-30 | 2026-03-11 and 2023-11-14 |
| Outside audit | **Yes**, Trail of Bits, January 2024 | **None** | None mentioned |
| Published flaws | 2 in RustSec, both fixed in 0.10.3 | None in RustSec; 1 at GitHub (GHSA-253q-9q78-63x4, serious, ML-KEM handshakes with a pre-shared key), fixed in 2.2.0 | None in RustSec |
| Overwrites keys | No | Keys of the connection, not its copy of the session key | The same, by its source |
| Tried here | Yes | Memory and builds only | Source read only |

- **The audit** ([report](https://github.com/trailofbits/publications/blob/master/reviews/2024-03-agilebits-snow-securityreview.pdf)):
  two people, four engineer-weeks, commissioned by AgileBits (1Password), of commit `009411d2`. 10 findings: 1 medium, 1 low, 8
  informational. 8 are resolved. Two are not: TOB-SNOW-2 (patterns with ephemeral keys known beforehand, not used here) and
  **TOB-SNOW-8, "Ephemeral keys are not cleared from memory"**. The source of 0.10.3 still overwrites nothing.
  The audit covers neither the changes since (0.10, `curve25519-dalek` 5) nor the libraries of the ciphers below `snow`.
- The README inside 0.10.3 still says "has not received any formal audit"; the one on the main branch names the audit since
  2026-12-01 ([pull request 211](https://github.com/mcginty/snow/pull/211)).
- **Advisories:** RUSTSEC-2024-0011 (a forged message moved the message counter; fixed in 0.9.5) and RUSTSEC-2026-0626 (state not
  rolled back after a bad handshake message; fixed in 0.10.2 and 0.9.7). Pin 0.10.2 or later. We would close the connection
  at the first bad message, so neither would have had much effect.
- **Dependencies:** 15 more compiled crates in `openecraft-core` (28 more entries in `Cargo.lock`, some never compiled), all
  pure Rust, without `ring`: `snow` and new versions of RustCrypto crates. `curve25519-dalek` 5.1 comes beside the 4.1 of
  `x25519-dalek` and `ed25519-dalek`.
- **Minimum Rust** 1.87; the project uses 1.97.0.

## Targets

`openecraft-core` with a call into `snow` builds with Rust 1.97.0 for `wasm32-unknown-unknown` and for `wasm32-wasip1`, with
`default-features = false` and the features `std`, `use-chacha20poly1305`, `use-blake2`, `use-curve25519` and `use-getrandom`. It needs no
`cfg(target_arch)`. The other crates of the workspace and the web pages were not built with it.

## The handshake

`Noise_XXpsk0_25519_ChaChaPoly_BLAKE2s`, the guest as initiator, the key of the session file as the PSK:

```text
guest -> host   MAGIC "OECSHARE/5\r\n"
host  -> guest  32 random bytes                       } both are the Noise prologue
guest -> host   psk, e               48 bytes         the guest proves the session key
host  -> guest  e, ee, s, es         96 bytes         the host proves the session key and its device key
guest -> host   s, se                64 bytes         the guest proves its device key
both            the names of user and computer, as the first transport message
```

- **Why the random bytes of the host:** without them a recorded first message, sent again, is accepted (tried), and the host
  answers somebody who does not hold the key. In the prologue they make a replay fail. The prologue is what Noise has for data
  exchanged before the handshake.
- **Refusal:** the three messages have fixed lengths, so the host can answer a wrong key with 96 random bytes, as today with 32.
- **Not `XXpsk2` with the host as initiator**, which needs no random bytes of its own: there a program without the key that
  poses as the host learns the device key of the guest.

## Properties

"Tried" is a run of the throwaway trial program, not a test of the product.

| Property | Today | With `snow` | Tried | Holds |
| --- | --- | --- | --- | --- |
| Host answers nothing keyed before the guest proved the key | Proof of the guest first | Message 1 needs the PSK | Wrong key and replay refused at message 1 | Yes, with the random bytes in the prologue |
| The key is never sent | Keyed hashes | PSK mixed into the keys | By design of Noise | Yes |
| Forward secrecy | X25519 per connection | `ee` | By design of Noise | Yes |
| Each side proves its device key and learns the other's | Ed25519 signature of the transcript | `s, es` and `s, se` | Both learn the right key | Yes |
| A device proof of another connection is worth nothing | Signature covers the transcript | The proof is a key exchange with this connection's keys | By design of Noise | Yes |
| Who lacks the key does not learn who connects | Sent sealed after both proofs | `s` is encrypted under the PSK | By design of Noise | Yes |
| A public half that agrees on nothing is refused | `was_contributory` | **`snow` accepts it** | A device key of zeros was accepted; `was_contributory` finds it | Yes, with a check of ours on each public key received |
| Codes on both screens | Hash of both device keys and two random numbers | Unchanged, above the connection | Not run | Yes |
| Approvals, readers, admissions | By device key | Unchanged, by the new text of the key | Not run | Yes, see below |
| Another version is refused | MAGIC in the transcript | MAGIC in the prologue | Another MAGIC refused | Yes |
| Changed handshake | Proofs fail | Tags fail | Each of the 208 bytes changed in turn, 208 refused | Yes |
| Changed, replayed, reordered, cut-off message | Keyed hash of number, length and bytes | Tag and counter of the library | All four refused | Yes |
| Length checked before the message is read | Own hash of the length | The length is a Noise message of its own, 20 bytes as today | Used in the speed runs | Yes |
| Deadlines, size limits, limits on handshakes | Around the reads | Unchanged: `snow` does no input or output | Not run | Yes |
| Random numbers of the operating system or none | `getrandom`, an error | The same `getrandom` 0.4, an error | Source read | Yes |
| **Keys are overwritten when they go** | `wipe`, with a test | **Nothing is overwritten** | See below | **No** |

<a id="keys-in-memory"></a>
### Keys in memory

One connection was made and closed in a new process, and its writable memory searched for either half of each key. 20 runs each,
the same result in all of them (for `snow`'s main stack 1 or 3 keys). A control with keys that were overwritten found none.

| Keys of messages found after the connection ended | Heap and threads | Main stack |
| --- | --- | --- |
| Today | 4 of 4 | 4 of 4 |
| `snow` | 4 of 4 | 1 or 3 of 4 |
| `clatter` | 0 of 2 | 2 of 2 |
| `snow` as built in, with `vendor/snow` | 1 of 4 | 1 of 4 |

The session key was found after each of the three, in part from the trial program's own copies.

**So today's code does not fully do what it says either.** `wipe` overwrites the `Keys` it holds, as its test checks, but not the
copies the compiler leaves on the stacks when a key is returned or moved. This is no way in from the network. The
sentence in "Limits" of collaboration.md ("the keys of each connection are overwritten when they go") promises too much and
should be corrected whatever is decided. It was measured in an optimised build with a hook in `Keys::new`.

## Remembered device keys

Nobody has to approve or compare anything again:

- The file `share-device.key` stays. Its Ed25519 seed gives the X25519 key by the standard conversion
  (`SigningKey::to_scalar_bytes`), and a remembered public key converts without the private one
  (`VerifyingKey::to_montgomery`). Tried: the key the host learns from Noise is the converted key it remembers.
- `share-known.json` and the remembered readers are converted once. The converted lists need a mark or a name of their own, since
  both kinds of key are 64 hexadecimal digits.
- The text of every device key changes. Who wrote one down (`--confirm-host`, `OPENECRAFT_CONFIRM_HOST`) has to look it up again.
- Codes are new for each request, today as well.
- For the reviewer: this uses one key pair for signatures in the old program and for key exchange in the new one. The other way
  is a new X25519 key for each user, and then every known computer is met with the warning of a changed key once.

## Long messages and speed

A message is one Noise message with its length, then parts of at most 65,519 bytes with 16 bytes of tag each: 131 KB more for
512 MiB. Nothing is passed on before the last part holds. One message over loopback, seal to open, three runs, 4 cores of a
Xeon at 2.3 GHz:

| Message | Today | `snow`, ChaChaPoly | `snow`, AESGCM |
| --- | --- | --- | --- |
| 1 MiB | 1.5 to 3.6 ms | 2.1 to 2.5 ms | 2.0 to 2.4 ms |
| 64 MiB | 218 to 221 ms | 105 to 136 ms | 111 to 160 ms |
| 512 MiB | 1.7 to 1.8 s | 0.8 to 1.1 s | 0.9 to 1.1 s |

The handshake takes 0.4 ms of computing for both sides together. ChaChaPoly is as fast as AESGCM here and does not depend on
instructions of the processor.

## If the decision is A or B

- Raise MAGIC to `OECSHARE/5`. Today a host closes the connection of another version without a word, and the guest takes it for
  busy and then for gone: the clear message in all languages has to be built. An old program cannot be changed, so what it
  shows of a new host has to be tried.
- Rewrite `wire.rs` and its tests, the device proof in `peer.rs`, and the conversion of the lists.
- Amend ADR 0008 and collaboration.md; a changelog fragment: everyone who shares a folder updates together.
- Planned here was a review by a person with experience in cryptography before the merge. None took place: the contributor
  decided on 2026-12-26 not to ask for one. The reviews so far were made by AI agents.
