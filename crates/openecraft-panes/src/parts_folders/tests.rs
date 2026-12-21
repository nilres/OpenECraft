use super::*;
use openecraft_core::fsys::MemoryFs;
use openecraft_parts::portal::{Attachment, AttachmentKind};
use openecraft_parts::{base64, Mesh3d, Part, Shared};

fn part(number: &str) -> Part {
    Part { number: number.into(), description: "Contactor".into(), manufacturer: "ACME".into(), ..Default::default() }
}

/// A database of an earlier version: a part with a picture, a 3D model and a file on a parts
/// server, and plain ones, not sorted.
fn earlier() -> PartsDb {
    let mesh = Mesh3d { vertices: vec![[0.0, 0.0, 0.0], [45.0, 0.0, 0.0], [0.0, 90.5, 0.0]], triangles: vec![[0, 1, 2]], colors: Vec::new() };
    let server = Attachment { id: "f-17".into(), name: "manual.pdf".into(), kind: AttachmentKind::Manual, size: 3 };
    let full = Part { picture: base64::encode(b"\xff\xd8 picture"), model_3d: Some(Shared::new(mesh)), attachments: vec![server], ..part("ACME.K1") };
    PartsDb { parts: vec![part("ACME.K3"), full, part("acme.k2")] }
}

/// A folder of the list as the parts folders spell it on this system.
fn path(root: &str, name: &str) -> String {
    Path::new(root).join(name).display().to_string()
}

fn numbers(db: &PartsDb) -> Vec<&str> {
    db.parts.iter().map(|p| p.number.as_str()).collect()
}

/// Parts folders on a disk in memory, the first start of this version when `folders` is none.
fn folders(fs: &Arc<MemoryFs>, folders: Option<Folders>) -> PartsFolders {
    PartsFolders::new(folders, PathBuf::from("/data/parts"), Box::new(Native(fs.clone())))
}

#[test]
fn the_database_of_an_earlier_version_moves_into_the_default_folder_with_every_part() {
    let fs = MemoryFs::shared();
    let mut parts = folders(&fs, None);
    assert!(parts.waiting() && parts.kept().is_none());
    assert_eq!(parts.poll(), None, "nothing is read before the stored database arrived");
    parts.arrived(earlier());
    let db = parts.poll().unwrap();
    let mut sorted = earlier();
    sorted.sort();
    assert_eq!(db, sorted, "every part comes back as it was");
    assert!(parts.in_folder());
    assert_eq!(parts.kept(), Some(&Folders { list: vec![path("/data/parts", "default")], active: 0 }));
    assert!(fs.exists(Path::new("/data/parts/default/parts/ACME/K1.jpg")));
    // The next start reads the folder.
    let mut next = folders(&fs, parts.kept().cloned());
    assert_eq!(next.poll(), Some(sorted));
}

#[test]
fn a_database_that_cannot_move_stays_in_the_store_and_tells_why() {
    let fs = MemoryFs::shared();
    let mut parts = folders(&fs, None);
    // Two parts of one number would take one file.
    parts.arrived(PartsDb { parts: vec![part("ACME.K1"), part("ACME.K1")] });
    assert_eq!(parts.poll(), None);
    assert!(parts.off() && parts.kept().is_none());
    assert!(parts.take_trouble().is_some_and(|why| why.contains("ACME.K1")));
}

#[test]
fn a_start_that_lost_the_list_does_not_move_the_database_again_over_later_edits() {
    let fs = MemoryFs::shared();
    let mut parts = folders(&fs, None);
    parts.arrived(earlier());
    let mut db = parts.poll().unwrap();
    db.upsert(part("ACME.NEW"));
    parts.writer(&db).unwrap().run(&db).unwrap();
    // The settings were not written before the app ended: the store's old value arrives again.
    let mut again = folders(&fs, None);
    again.arrived(earlier());
    assert!(again.poll().unwrap().get("ACME.NEW").is_some());
}

#[test]
fn a_save_writes_only_when_the_parts_changed_and_removes_deleted_parts() {
    let fs = MemoryFs::shared();
    let mut parts = folders(&fs, None);
    parts.arrived(earlier());
    let mut db = parts.poll().unwrap();
    assert!(parts.writer(&db).is_none(), "unchanged: nothing to write");
    db.parts.retain(|p| p.number != "ACME.K3");
    parts.writer(&db).unwrap().run(&db).unwrap();
    assert!(parts.writer(&db).is_none());
    assert_eq!(numbers(&open(&*fs, Path::new("/data/parts/default"))), numbers(&db));
}

#[test]
fn switching_folders_keeps_the_edits_of_each() {
    let fs = MemoryFs::shared();
    migrate(&*fs, Path::new("/share/parts"), &PartsDb { parts: vec![part("B.1")] }).unwrap();
    let mut parts = folders(&fs, None);
    parts.arrived(PartsDb { parts: vec![part("A.1")] });
    let mut db = parts.poll().unwrap();
    let b = parts.add("/share/parts");
    // An edit in A, then B.
    db.upsert(part("A.2"));
    parts.switch(b, &db).unwrap();
    db = parts.poll().unwrap();
    assert_eq!(numbers(&db), ["B.1"]);
    // An edit in B, then back to A: both edits are there.
    db.upsert(part("B.2"));
    parts.switch(0, &db).unwrap();
    db = parts.poll().unwrap();
    assert_eq!(numbers(&db), ["A.1", "A.2"]);
    parts.switch(b, &db).unwrap();
    assert_eq!(numbers(&parts.poll().unwrap()), ["B.1", "B.2"]);
    assert_eq!(parts.kept().unwrap().active, b);
}

#[test]
fn reset_starts_an_empty_folder_and_keeps_the_old_one_to_switch_back_to() {
    let fs = MemoryFs::shared();
    let mut parts = folders(&fs, None);
    parts.arrived(earlier());
    let mut db = parts.poll().unwrap();
    db.upsert(part("ACME.EDITED"));
    let dir = parts.reset(&db, "2026-12-20").unwrap();
    assert_eq!(dir, Path::new("/data/parts/2026-12-20"));
    assert_eq!(parts.poll().unwrap(), PartsDb { parts: Vec::new() });
    assert_eq!(parts.kept().unwrap().list, [path("/data/parts", "default"), path("/data/parts", "2026-12-20")]);
    // A second reset on the same day gets a folder of its own.
    assert_eq!(parts.reset(&PartsDb { parts: Vec::new() }, "2026-12-20").unwrap(), Path::new("/data/parts/2026-12-20-2"));
    parts.poll().unwrap();
    parts.switch(0, &PartsDb { parts: Vec::new() }).unwrap();
    let back = parts.poll().unwrap();
    assert_eq!(back.parts.len(), earlier().parts.len() + 1);
    assert!(back.get("ACME.EDITED").is_some());
}

#[test]
fn the_list_takes_a_folder_once_and_never_drops_the_active_one() {
    let mut list = Folders { list: vec!["/a".into(), "/b".into()], active: 1 };
    assert_eq!(list.add("/b"), 1);
    assert_eq!(list.add("/c"), 2);
    assert!(!list.remove(1));
    assert!(list.remove(0));
    assert_eq!((list.active(), list.list.len()), (Some("/b"), 2));
    assert_eq!(Folders::name("C:\\data\\parts\\default"), "default");
    assert_eq!(Folders::name("/share/parts/"), "parts");
}

#[test]
fn a_save_leaves_the_parts_another_program_added_or_changed_in_the_folder() {
    let fs = MemoryFs::shared();
    let mut parts = folders(&fs, None);
    parts.arrived(PartsDb { parts: vec![part("ACME.K1")] });
    let mut db = parts.poll().unwrap();
    // A `git pull` or a colleague on a share adds a part and changes one.
    let dir = Path::new("/data/parts").join(DEFAULT);
    parts_folder::write(&*fs, &dir, &[part("ACME.PULLED"), Part { description: "Changed elsewhere".into(), ..part("ACME.K1") }]).unwrap();
    db.upsert(part("ACME.K2"));
    parts.writer(&db).unwrap().run(&db).unwrap();
    let read = open(&*fs, &dir);
    assert_eq!(numbers(&read), ["ACME.K1", "ACME.K2", "ACME.PULLED"]);
    assert_eq!(read.parts[0].description, "Changed elsewhere");
}

#[test]
fn a_failed_write_is_taken_again_by_the_next_with_its_deletions() {
    let fs = MemoryFs::shared();
    let mut parts = folders(&fs, None);
    parts.arrived(PartsDb { parts: vec![part("ACME.K1"), part("ACME.K2")] });
    let mut db = parts.poll().unwrap();
    db.parts.retain(|p| p.number != "ACME.K1");
    db.upsert(part("ACME.K3"));
    // The temporary file of K3 cannot be written: a folder is in its place.
    let blocked = Path::new("/data/parts").join(DEFAULT).join("parts/ACME/K3.json.tmp");
    fs.create_dir_all(&blocked).unwrap();
    assert!(parts.writer(&db).unwrap().run(&db).is_err());
    assert!(parts.take_trouble().is_some());
    fs.remove_dir(&blocked).unwrap();
    parts.writer(&db).expect("the edits are written again").run(&db).unwrap();
    assert_eq!(numbers(&open(&*fs, &Path::new("/data/parts").join(DEFAULT))), ["ACME.K2", "ACME.K3"]);
}

#[test]
fn a_switch_right_after_a_failed_write_writes_its_edits_into_the_folder_left() {
    let fs = MemoryFs::shared();
    migrate(&*fs, Path::new("/share/parts"), &PartsDb { parts: vec![part("B.1")] }).unwrap();
    let mut parts = folders(&fs, None);
    parts.arrived(PartsDb { parts: vec![part("ACME.K1")] });
    let mut db = parts.poll().unwrap();
    let b = parts.add("/share/parts");
    db.upsert(part("ACME.K2"));
    let blocked = Path::new("/data/parts").join(DEFAULT).join("parts/ACME/K2.json.tmp");
    fs.create_dir_all(&blocked).unwrap();
    assert!(parts.writer(&db).unwrap().run(&db).is_err());
    fs.remove_dir(&blocked).unwrap();
    // The failure was not taken by a poll before the switch (the save ran on another thread).
    parts.switch(b, &db).unwrap();
    assert_eq!(numbers(&open(&*fs, &Path::new("/data/parts").join(DEFAULT))), ["ACME.K1", "ACME.K2"]);
    assert_eq!(numbers(&parts.poll().unwrap()), ["B.1"]);
    assert!(parts.take_trouble().is_some(), "the failed write is still told");
}

#[test]
fn two_failed_writes_are_both_taken_again_by_the_next() {
    let fs = MemoryFs::shared();
    let mut parts = folders(&fs, None);
    parts.arrived(PartsDb { parts: vec![part("ACME.K1")] });
    let mut db = parts.poll().unwrap();
    let dir = Path::new("/data/parts").join(DEFAULT);
    let blocked = [dir.join("parts/ACME/K2.json.tmp"), dir.join("parts/ACME/K3.json.tmp")];
    for b in &blocked {
        fs.create_dir_all(b).unwrap();
    }
    // The next save is handed out before the one before ran, and both fail.
    db.upsert(part("ACME.K2"));
    let first = (parts.writer(&db).unwrap(), db.clone());
    db.upsert(part("ACME.K3"));
    let second = (parts.writer(&db).unwrap(), db.clone());
    assert!(first.0.run(&first.1).is_err());
    assert!(second.0.run(&second.1).is_err());
    for b in &blocked {
        fs.remove_dir(b).unwrap();
    }
    parts.writer(&db).expect("the edits are written again").run(&db).unwrap();
    assert_eq!(numbers(&open(&*fs, &dir)), ["ACME.K1", "ACME.K2", "ACME.K3"]);
}

#[test]
fn the_example_catalog_and_the_bundled_catalogs_move_without_a_change() {
    let fs = MemoryFs::shared();
    migrate(&*fs, Path::new("/example"), &PartsDb::default()).unwrap();
    let bundled: Vec<Part> = openecraft_parts::bundled::all().unwrap().into_iter().flat_map(|b| b.parts).collect();
    let mut seen = std::collections::BTreeSet::new();
    let bundled = PartsDb { parts: bundled.into_iter().filter(|p| seen.insert(p.number.to_lowercase())).collect() };
    migrate(&*fs, Path::new("/bundled"), &bundled).unwrap();
}
