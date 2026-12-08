use super::*;
use crate::fsys::{Fs, Lock};
use std::sync::Arc;

/// The changes of a batch made on `disk` through the encoded buffer, as by the worker.
fn replay(batch: &Batch, disk: &dyn FileSystem) {
    let decoded = Batch::decode(&batch.encode().unwrap()).unwrap();
    assert_eq!(&decoded, batch, "a batch survives its encoding");
    for change in &decoded.changes {
        apply(disk, change).unwrap_or_else(|e| panic!("{change:?} fails on the disk: {e}"));
    }
}

/// Some work of a store: folders, writes, an exclusive create, an atomic save, renames
/// of a file and a folder, removals and flushes.
fn work(fs: &dyn FileSystem, root: &Path) {
    fs.create_dir_all(&root.join("pages")).unwrap();
    fs.write(&root.join("project.json"), b"{}").unwrap();
    fs.create_new(&root.join(".lock"), b"me").unwrap();
    fs.write(&root.join("pages").join("1.json"), b"one").unwrap();
    fs.write_atomic(&root.join("pages").join("1.json"), b"one, changed").unwrap();
    fs.write(&root.join("pages").join("2.json"), b"two").unwrap();
    fs.rename(&root.join("pages").join("2.json"), &root.join("pages").join("3.json")).unwrap();
    fs.create_dir_all(&root.join("old").join("deep")).unwrap();
    fs.write(&root.join("old").join("deep").join("x"), b"x").unwrap();
    fs.rename(&root.join("old"), &root.join("new")).unwrap();
    fs.copy(&root.join("project.json"), &root.join("copy.json")).unwrap();
    fs.flush(&root.join("pages").join("1.json")).unwrap();
    fs.create_dir_all(&root.join("empty")).unwrap();
    fs.remove_dir(&root.join("empty")).unwrap();
    fs.remove_file(&root.join(".lock")).unwrap();
    fs.flush(root).unwrap();
}

#[test]
fn the_disk_ends_as_the_mirror_after_the_replay() {
    let root = Path::new("/opfs/Plant.oecproj");
    let mirror = MirrorFs::new(7);
    work(&mirror, root);
    let disk = MemoryFs::new();
    replay(&mirror.take(), &disk);
    assert_eq!(snapshot(&disk, Path::new("/opfs")).unwrap(), snapshot(&mirror, Path::new("/opfs")).unwrap());
    assert_eq!(disk.read(&root.join("pages").join("1.json")).unwrap(), b"one, changed");
    assert!(disk.is_file(&root.join("new").join("deep").join("x")) && !disk.exists(&root.join(".lock")));
}

#[test]
fn every_prefix_of_the_log_is_a_state_the_mirror_went_through() {
    // A page killed after any change leaves the disk as the mirror was after it: the
    // atomic save leaves the old or the new content, never a missing file.
    let root = Path::new("/opfs/p");
    let mirror = MirrorFs::new(1);
    mirror.create_dir_all(root).unwrap();
    mirror.write(&root.join("a"), b"old").unwrap();
    let before = mirror.take();
    mirror.write_atomic(&root.join("a"), b"new").unwrap();
    let save = mirror.take();
    assert_eq!(save.changes.len(), 2, "a write of the temporary file and a rename");
    for cut in 0..=save.changes.len() {
        let disk = MemoryFs::new();
        replay(&before, &disk);
        replay(&Batch { first: save.first, changes: save.changes[..cut].to_vec() }, &disk);
        let a = disk.read(&root.join("a")).unwrap();
        assert!(a == b"old" || a == b"new", "after {cut} changes");
    }
}

#[test]
fn changes_are_numbered_across_batches_and_confirmed() {
    let mirror = MirrorFs::new(1);
    assert_eq!(mirror.take(), Batch { first: 1, changes: Vec::new() }, "nothing logged");
    mirror.create_dir_all(Path::new("/d")).unwrap();
    mirror.write(Path::new("/d/a"), b"a").unwrap();
    let first = mirror.take();
    assert_eq!((first.first, first.last()), (1, 2));
    mirror.write(Path::new("/d/b"), b"b").unwrap();
    let second = mirror.take();
    assert_eq!((second.first, second.last(), mirror.logged()), (3, 3, 3));
    assert_eq!(mirror.confirmed(), 0);
    mirror.confirm(3);
    mirror.confirm(2);
    assert_eq!(mirror.confirmed(), 3, "a late answer never takes a confirmation back");
}

#[test]
fn failed_calls_are_not_logged() {
    let mirror = MirrorFs::new(1);
    assert!(mirror.write(Path::new("/missing/a"), b"a").is_err());
    assert!(mirror.remove_file(Path::new("/nothing")).is_err());
    assert!(mirror.rename(Path::new("/nothing"), Path::new("/else")).is_err());
    mirror.create_dir_all(Path::new("/d")).unwrap();
    mirror.write(Path::new("/d/a"), b"a").unwrap();
    assert_eq!(mirror.create_new(Path::new("/d/a"), b"b").unwrap_err().kind(), ErrorKind::AlreadyExists);
    assert_eq!(mirror.take().changes.len(), 2, "only the folder and the write");
}

#[test]
fn after_a_failure_of_the_worker_changes_are_refused_and_reads_go_on() {
    let mirror = MirrorFs::new(1);
    mirror.create_dir_all(Path::new("/d")).unwrap();
    mirror.write(Path::new("/d/a"), b"a").unwrap();
    mirror.fail("quota exceeded");
    mirror.fail("later");
    assert_eq!(mirror.failure().as_deref(), Some("quota exceeded"), "the first failure is kept");
    let refused = mirror.write(Path::new("/d/a"), b"b").unwrap_err();
    assert!(refused.to_string().contains("quota exceeded"));
    assert!(mirror.flush(Path::new("/d/a")).is_err());
    assert_eq!(mirror.read(Path::new("/d/a")).unwrap(), b"a", "the memory is unchanged");
    assert_eq!(mirror.logged(), 2);
}

#[test]
fn a_loaded_snapshot_is_not_logged_and_reads_as_the_disk() {
    let disk = MemoryFs::new();
    work(&disk, Path::new("/opfs/q"));
    disk.link(Path::new("/opfs/q/link"), Path::new("/opfs/q/project.json")).unwrap();
    let entries = snapshot(&disk, Path::new("/opfs")).unwrap();
    assert!(entries.iter().all(|(p, _)| !p.ends_with("link")), "links are left out");
    for (i, (path, _)) in entries.iter().enumerate() {
        if let Some(dir) = path.parent().filter(|d| *d != Path::new("/opfs")) {
            assert!(entries[..i].iter().any(|(p, b)| p == dir && b.is_none()), "{} after its folder", path.display());
        }
    }
    let mirror = MirrorFs::new(1);
    mirror.load(entries.clone()).unwrap();
    assert_eq!(mirror.logged(), 0);
    assert_eq!(snapshot(&mirror, Path::new("/opfs")).unwrap(), entries);
}

#[test]
fn a_damaged_batch_is_refused() {
    let mirror = MirrorFs::new(1);
    work(&mirror, Path::new("/opfs/r"));
    let data = mirror.take().encode().unwrap();
    for cut in 0..data.len() {
        assert_eq!(Batch::decode(&data[..cut]).unwrap_err().kind(), ErrorKind::InvalidData, "cut at {cut}");
    }
    let mut longer = data.clone();
    longer.push(0);
    assert!(Batch::decode(&longer).is_err(), "data after the last change");
    let mut version = data.clone();
    version[4] = VERSION + 1;
    assert!(Batch::decode(&version).is_err(), "another version");
    let mut tag = data;
    tag[17] = 99;
    assert!(Batch::decode(&tag).is_err(), "an unknown change");
}

#[test]
fn locks_hold_on_a_mirror_with_the_nonce_of_the_page() {
    let mirror = Arc::new(MirrorFs::new(0xfeed));
    assert_eq!(mirror.nonce(), 0xfeed);
    assert_ne!(mirror.id(), MirrorFs::new(0xfeed).id(), "every mirror has an id of its own");
    let fs: Fs = mirror.clone();
    fs.create_dir_all(Path::new("/l")).unwrap();
    let held = Lock::take(&fs, Path::new("/l/.lock"), "editor").unwrap();
    assert_eq!(Lock::take(&fs, Path::new("/l/.lock"), "other").unwrap_err().kind(), ErrorKind::AlreadyExists);
    assert!(String::from_utf8(mirror.read(Path::new("/l/.lock")).unwrap()).unwrap().contains("000000000000feed"));
    drop(held);
    assert!(!fs.exists(Path::new("/l/.lock")));
    let disk = MemoryFs::new();
    replay(&mirror.take(), &disk);
    assert!(!disk.exists(Path::new("/l/.lock")), "the removal of the lock reaches the disk");
}
