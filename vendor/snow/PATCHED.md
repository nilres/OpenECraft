# Patched copy of snow 0.10.3

Used through `[patch.crates-io]` in the root `Cargo.toml`. It is the Noise Protocol Framework of
the connections of a shared folder (`crates/openecraft-core/src/store/share/wire.rs`, ADR 0008).

The released 0.10.3 leaves its keys in memory (finding TOB-SNOW-8 of its audit,
[issue 203](https://github.com/mcginty/snow/issues/203)). This copy is the commit
[`acb732b`](https://github.com/mcginty/snow/commit/acb732b73f63f0e4dae6a55867f7765a065ba508)
("zeroize wip", 2026-12-01) of the maintainer's own branch `zeroize`, which is 0.10.3 with the
feature `zeroize`: it overwrites the private keys, the pre-shared key, the chaining key, the
cipher keys and the buffers they are made in when they go. No released version has it yet.

**The code in `src/`, `build.rs` and `tests/` is that commit, unchanged.** Left out: the examples, the
test vectors (3 MB) with their test, the benchmarks and the files of its CI. `Cargo.toml` is the one
`cargo package` writes, without the entries of these files and the lint settings of the project.

**The exact difference to the released 0.10.3 is `zeroize.patch`** (`src/` and the new `tests/zeroize.rs`):
the release with that patch applied is the code of this folder.

**The published audit of `snow` does not cover this change.** Trail of Bits reviewed the commit
`009411d2` in January 2024; the change is of December 2026 and marked as work in progress by its author.

`README.md`, `Cargo.toml.orig` and `.gitignore` differ from the release too: the first two are those of the
commit, the last is ours. The copy was compared with the published release and with a clone of the commit by
the one who made it, not by a second person.

The tests of this copy, to be run after every change here: `cargo test --manifest-path vendor/snow/Cargo.toml` (`tests/zeroize.rs`
looks for the keys in memory that is given back).

Remove this copy and the patch entry once a release of `snow` contains the feature, and run
the tests of `store::share` with it.
