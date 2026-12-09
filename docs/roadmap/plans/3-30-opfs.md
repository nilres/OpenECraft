# Plan 3.30: The browser's private file system

Roadmap item [3.30](../phase-3-project-file.md#3-30) (file system layer), the part left after #507: the browser's
implementation of `FileSystem` on the origin private file system (OPFS), so that the store conformance suite and
the journal tests run on every implementation. Used by [3.14](../phase-3-project-file.md#3-14) (the web editor saves
to OPFS), [3.26](../phase-3-project-file.md#3-26) (journal) and [3.27](../phase-3-project-file.md#3-27) (open
cache). Cited code is `master` at `8f38e46cb`. Browser behaviour is from the specifications (File System Standard,
WHATWG) and was not run here: **Assumption** marks it.

## The problem

`FileSystem` (`crates/openecraft-base/src/fsys.rs`) is synchronous: the stores call `read`, `write`, `rename`,
`list` and `flush` and use the answer at once, and the journal and the folder store are written that way. The
browser offers files to a page only asynchronously: `FileSystemDirectoryHandle.getFileHandle`, `removeEntry` and
`File.arrayBuffer` return promises. Synchronous file access exists only as `FileSystemSyncAccessHandle`, which a
**dedicated worker** gets (`createSyncAccessHandle`), and even there opening a file, a folder, a removal and a move
stay asynchronous; only `read`, `write`, `truncate`, `getSize` and `flush` of an open handle are synchronous. The
editor (egui on the page's canvas) runs on the page's thread, which must never block.

## Options

1. **A worker that owns the files, the page waiting for its answers** (`SharedArrayBuffer` and `Atomics.wait`).
   Rejected: `Atomics.wait` is not allowed on the page's thread, so the page cannot wait at all; `SharedArrayBuffer`
   also needs cross-origin isolation (`Cross-Origin-Opener-Policy: same-origin`,
   `Cross-Origin-Embedder-Policy: require-corp`), which `trunk serve` does not send without configuration, the Docker
   site (`installer/docker/editor-web.conf`) does not send, a static host (GitHub Pages) cannot send, and which
   breaks the cross-origin requests of the editor (parts servers, the EPLAN Data Portal) that answer without CORP.
2. **The whole editor in a worker** (egui on an `OffscreenCanvas`, files synchronous there). Rejected for now:
   eframe draws on the page's canvas and takes its events there; moving it is far larger than this item, and opening
   files and folders stays asynchronous in a worker too.
3. **Asynchronous stores** (`async fn` in `FileSystem`, or JSPI). Rejected: every store, the journal, the command
   line and the tests would turn asynchronous for one platform, and JSPI is not in every browser.
4. **A mirror in memory, written behind to OPFS by a worker** (chosen). The page keeps the files of the open project
   folders in memory and answers every call at once; every change is logged in order; a dedicated worker takes the
   log in batches and makes the changes on OPFS with synchronous access handles; the folder is read back into the
   mirror when it is opened (asynchronously, before the store opens).

## The design

**`MirrorFs`** (`crates/openecraft-base/src/fsys/mirror.rs`, no browser code, tested natively): a `MemoryFs` with an
ordered log of `Change`s (`Write`, `Rename`, `RemoveFile`, `RemoveDir`, `CreateDir`, `Flush`) numbered from 1. A
failed call logs nothing, nor does a `create_dir_all` of a folder that exists or a rename onto itself (a worker
without `move` would copy the file onto itself and remove it); a path the worker could not make (not rooted, empty,
`..`, a drive, a name that is no UTF-8 or holds a `\`) is refused before the memory changes, and paths go to the
worker in one spelling (`wire`: a `/` and the names joined by `/`). `take()` hands the changes since the last call to the page's glue as a `Batch`, which
`Batch::encode` makes one buffer (a versioned binary format, transferred to the worker without a copy); the batch
carries the id of its mirror, and the worker's answers carry it back, so that an answer for the mirror of a project
closed meanwhile is not taken by the next one. `confirm(mirror, n)` takes the worker's answer (ignoring one for
another mirror, for a change not handed out or after a failure); `confirmed()` says which changes the worker made (a
snapshot sees them), durable up to the last confirmed `Flush`. `fail(mirror, n, message)` takes a failure of the
worker on change `n` (quota used up, OPFS cleared): the changes before `n` are made, the changes not handed out yet
never are, no later answer is taken (the disk keeps a prefix of the log), and every later change is refused, so the
journal turns the editor read-only (3.26) instead of losing an operation; a second failure, or one for a change not
handed out, is ignored too. `load(mirror, as_of, snapshot)` takes a `snapshot` of a folder that the worker read (the
folder first, so an empty one exists too) without logging it; `as_of` is the last change of the mirror the worker had
made before it began to read, as the worker may make a batch while it reads. It is refused (`ResourceBusy`) when the
snapshot is older than a change logged (`as_of < logged()`), for another mirror, and after a failure with its message
for good: the page has to be loaded again. Otherwise it replaces what the mirror held below the folder once the whole
snapshot was checked, counts `as_of` as confirmed and gives the mirror a new id: the caches of the process
(`store::layout` keeps hashes, backups and the files it read by the id of the file system and the path) then forget
what they knew of a folder whose files were swapped. No batch carries the old id any more, as every change was
made. `apply` is the reference of how the worker makes one change; the native tests
replay batches through it.

**Order is the contract.** Changes are never merged or reordered, not even two writes of one file in one batch:
a page killed at any time leaves the changes up to some point of the log, as a disk does after a crash. The atomic
save (`write_atomic`: a temporary file, then a rename) and the journal's appends then keep their guarantees. `flush`
logs a barrier and returns at once; the worker flushes the files written before it before it confirms the barrier.
A change confirmed without a later confirmed barrier is made, not necessarily durable; a caller that needs
durability (the journal when hosting, 3.26) waits for the barrier's confirmation.

**The worker** (`openecraft/opfs.js`, beside `worker.js`; slice 2): takes `{batch: ArrayBuffer}` messages, decodes
them as `Batch::decode` does and makes each change in order: a write by `createSyncAccessHandle`, `truncate(0)`,
`write`, `flush` at a barrier and `close`; a rename by `FileSystemHandle.move`, replacing a file at the target, as
every atomic save ends in a rename onto the file it replaces (**Assumption**: `move` of OPFS entries exists and
replaces an existing target file in Chromium, Safari and Firefox at the versions the editor supports; a page test of
slice 2 checks both). A rename by a copy and a removal, or by a removal of the target first, is not atomic: a page
killed in between leaves the target torn or missing, which is what `write_atomic` exists to prevent. So the worker
needs a `move` that replaces: in a browser without one, projects are not opened writable on OPFS (the web editor
keeps its IndexedDB autosave there). It answers `{mirror, done: last}` or `{mirror, failed: number, message}`;
`{mirror, load: path}` answers a snapshot of a folder with `as_of`, the last change of that mirror it had made before
it began to read. Every answer carries the `mirror` of its batch. After a change it could not make, the worker
makes nothing more of that mirror: it drops the rest of the batch and every later batch of the mirror and answers
only the failure, so the disk keeps a prefix of the log (the glue may have posted later batches before the failure
arrived). The glue in `openecraft_ui::io` (slice 2, small: the page's worker already exists for routings) starts the
worker, posts `take()` after every frame that logged changes, and passes the answers to `confirm` and `fail`.

**Several tabs.** OPFS is shared by the tabs of an origin, the mirror is not. The worker holds a Web Lock
(`navigator.locks`) named after the project folder while it is open; a second tab that does not get it opens the
folder read-only, as a second program on a folder does until 5.11 (3.26). `MirrorFs::nonce` takes a number the page
drew (`crypto.getRandomValues`), so that lock files of two tabs differ. The mirror never reads the disk again after
`load`: a change another tab made behind it (without the lock) is seen only when the folder is read again. The
store conformance test checks a foreign change made through the mirror, not one made behind it.

**Limits, for later slices.** The mirror holds every file of the open folders in memory: right for the projects the
web editor holds in memory anyway, not for pages on demand (3.3), which will keep the size and time of a file not yet
read and fetch its content through the worker. The change times of the memory count from the load and would repeat
on the next load of the page, while the stamps of a split folder (`folder::Tracked`, kept with the editor's state)
take an equal size and time for an unchanged file. So `MirrorFs` reports no change times (`stat` and `list` give
`modified: None`): every stamp check hashes the file, as it does for a folder that was only read. The open cache
(3.27) and the quick check of the stamps need the real times of the files from the worker's snapshot
(`File.lastModified`), which needs a `MemoryFs` method to set a time (after #642, which changes `fsys.rs`): slice 3.
Until then `stamps::now` still writes and removes its clock file (`.oecclock.tmp`) at every save of a split folder,
two changes for the worker for a time it cannot read; giving the mirror real times in slice 3 makes the probe useful
again (`stamps.rs` is left alone here, open pull requests change it). The journal's `append` (#642) is a whole write
in the log until the mirror overrides it with an `Append` change (a new tag, wire version 2). The module doc of
`fsys.rs` still names the browser's file system as to come; it gets `mirror::MirrorFs` beside `Native` and
`MemoryFs` once #642, which changes that file, is in.

## Slices

1. **Mirror and protocol** (this pull request): `MirrorFs`, `Batch` with its encoding, `apply`, `snapshot`; its
   tests (the shared file system contract and locks, order, every prefix a state the mirror went through, numbering,
   answers of another mirror, failures, loads, damaged batches), and the store conformance suite and the foreign
   change check on the mirror with every reopen reading the store's folder from what the replayed log left on a disk.
2. **Worker and glue**: `opfs.js`, the glue in `openecraft_ui::io`, the Web Lock, a page test in a browser
   (`wasm-bindgen-test` in a headless browser in CI); the journal tests (3.26 PR 1, #642) on the mirror.
3. **The web editor on OPFS** (3.14): a project folder kept on OPFS instead of the IndexedDB autosave, with a
   migration of the autosaved project; the times of the snapshot for the stamps and the open cache; `Append`. The
   project folder store (`store::layout`) still reads the clock and the process id of std (`new_id`, the daily
   backups), which panic on wasm32: they move to the caller or the file system (`nonce`, a time the page gives), and
   a check on wasm keeps them out. The store conformance test on the mirror runs natively only until then.

Project files: unchanged.
