use super::*;
use crate::fsys::MemoryFs;
use std::time::UNIX_EPOCH;

const DIR: &str = "/mem/stamps";

/// The files of the folder as the listing gives them.
fn listed(fs: &MemoryFs) -> Vec<Listed> {
    let mut files: Vec<Listed> = fs.list(Path::new(DIR)).unwrap().into_iter().filter(|e| !e.stat.is_dir).map(|e| Listed { name: e.name, path: e.path, stat: e.stat }).collect();
    files.sort_by(|a, b| a.name.cmp(&b.name));
    files
}

/// A coarse folder (2 s steps) with three files written a while ago.
fn folder() -> MemoryFs {
    let fs = MemoryFs::coarse();
    fs.create_dir_all(Path::new(DIR)).unwrap();
    for (name, content) in [("a.json", "alpha"), ("b.json", "bravo"), ("c.json", "charlie")] {
        fs.write(&Path::new(DIR).join(name), content.as_bytes()).unwrap();
    }
    fs.advance(Duration::from_secs(10));
    fs
}

fn check_now(fs: &MemoryFs, known: &Table) -> Table {
    let taken = now(fs, Path::new(DIR));
    check(fs, &listed(fs), known, taken, &|_| true).unwrap()
}

#[test]
fn an_unchanged_folder_hashes_nothing() {
    let fs = folder();
    let first = check_now(&fs, &Table::new());
    assert_eq!(first.len(), 3);
    assert_eq!(first["a.json"].hash, hash(b"alpha"));
    let reads = fs.reads();
    assert!(check_now(&fs, &first) == first, "the stamps stay");
    assert_eq!(fs.reads(), reads, "nothing is read");
}

#[test]
fn a_touched_file_with_the_same_content_changes_only_its_stamp() {
    let fs = folder();
    let first = check_now(&fs, &Table::new());
    // A checkout writes the same content again, later.
    fs.write(&Path::new(DIR).join("b.json"), b"bravo").unwrap();
    fs.advance(Duration::from_secs(10));
    let reads = fs.reads();
    let second = check_now(&fs, &first);
    assert_eq!(fs.reads(), reads + 1, "only the touched file is read");
    assert_eq!(second["b.json"].hash, first["b.json"].hash);
    assert_ne!(second["b.json"].modified, first["b.json"].modified);
    assert!(second["a.json"] == first["a.json"] && second["c.json"] == first["c.json"]);
    // From then on it is known again.
    let reads = fs.reads();
    check_now(&fs, &second);
    assert_eq!(fs.reads(), reads);
}

#[test]
fn a_same_size_edit_in_the_time_step_of_the_stamp_is_found_when_the_table_is_written_later() {
    let fs = folder();
    let path = Path::new(DIR).join("a.json");
    // A save writes the file and stamps it in the same time step ...
    fs.write(&path, b"saved").unwrap();
    let stat = fs.stat(&path).unwrap();
    let mut table = check_now(&fs, &Table::new());
    table.insert("a.json".into(), Stamp::written(&stat, hash(b"saved")));
    assert!(table["a.json"].racy(Duration::from_secs(2)));
    // ... another program writes as many bytes in that step: size and time stay ...
    fs.write(&path, b"edits").unwrap();
    assert_eq!(fs.stat(&path).unwrap(), stat);
    // ... and the table is written a minute later (the open cache after a save).
    fs.advance(Duration::from_secs(60));
    let stored: Table = serde_json::from_str(&serde_json::to_string(&table).unwrap()).unwrap();
    assert!(stored == table);
    let checked = check_now(&fs, &stored);
    assert_eq!(checked["a.json"].hash, hash(b"edits"), "the edit is found");
    // The stamp taken now is older than its step: no longer racy.
    assert!(!checked["a.json"].racy(resolution(listed(&fs).iter().map(|f| &f.stat))));
    let reads = fs.reads();
    check_now(&fs, &checked);
    assert_eq!(fs.reads(), reads);
}

#[test]
fn a_linked_file_whose_target_changes_is_found() {
    let fs = folder();
    let target = Path::new("/mem/elsewhere/part.json");
    fs.create_dir_all(target.parent().unwrap()).unwrap();
    fs.write(target, b"first").unwrap();
    fs.link(&Path::new(DIR).join("link.json"), target).unwrap();
    fs.advance(Duration::from_secs(10));
    let first = check_now(&fs, &Table::new());
    assert_eq!(first["link.json"].hash, hash(b"first"));
    let link_before = listed(&fs).into_iter().find(|f| f.name == "link.json").unwrap().stat;
    // The target changes; the link itself does not.
    fs.write(target, b"other").unwrap();
    fs.advance(Duration::from_secs(10));
    assert_eq!(listed(&fs).into_iter().find(|f| f.name == "link.json").unwrap().stat, link_before);
    let second = check_now(&fs, &first);
    assert_eq!(second["link.json"].hash, hash(b"other"));
}

#[test]
fn a_file_named_by_its_content_is_never_read() {
    let fs = folder();
    let reads = fs.reads();
    let stamps = check(&fs, &listed(&fs), &Table::new(), now(&fs, Path::new(DIR)), &|name| name != "c.json").unwrap();
    assert_eq!(fs.reads(), reads + 2);
    assert!(stamps["c.json"].hash.is_empty() && stamps["c.json"].len == 7);
}

#[test]
fn the_resolution_follows_the_listed_times() {
    let at = |secs: u64, nanos: u32| Stat { modified: Some(UNIX_EPOCH + Duration::new(secs, nanos)), ..Stat::default() };
    assert_eq!(resolution(&[at(10, 0), at(12, 0)]), Duration::from_secs(2), "whole seconds: FAT");
    assert_eq!(resolution(&[at(10, 0), at(12, 300_000_000)]), Duration::from_millis(100));
    assert_eq!(resolution(&[at(10, 20_000_000), at(12, 300_000_000)]), Duration::from_millis(10));
    assert_eq!(resolution(&[at(10, 1_000), at(12, 0)]), Duration::from_millis(1), "at least 1 ms");
    // A stamp without the time it was taken, or without a change time, is always hashed.
    let stamp = Stamp::new(&at(10, 0), hash(b""), None);
    assert!(stamp.racy(Duration::from_millis(1)) && !stamp.holds(&at(10, 0), Duration::from_millis(1)));
    let taken = Stamp::new(&at(10, 0), hash(b""), Some(UNIX_EPOCH + Duration::from_secs(13)));
    assert!(taken.holds(&at(10, 0), Duration::from_secs(2)) && !taken.holds(&at(10, 0), Duration::from_secs(4)));
}

#[test]
fn a_link_is_hashed_at_every_check() {
    // Its target may lie on a file system with another clock and resolution.
    let fs = folder();
    let target = Path::new("/mem/elsewhere/item.json");
    fs.create_dir_all(target.parent().unwrap()).unwrap();
    fs.write(target, b"shared").unwrap();
    fs.link(&Path::new(DIR).join("link.json"), target).unwrap();
    fs.advance(Duration::from_secs(10));
    let first = check_now(&fs, &Table::new());
    assert!(first["link.json"].taken.is_none() && first["a.json"].taken.is_some());
    let reads = fs.reads();
    assert!(check_now(&fs, &first) == first);
    assert_eq!(fs.reads(), reads + 1, "only the link is read again");
}

#[test]
fn a_link_whose_target_is_gone_is_stamped_gone() {
    let fs = folder();
    fs.link(&Path::new(DIR).join("link.json"), Path::new("/mem/nowhere/item.json")).unwrap();
    let stamps = check_now(&fs, &Table::new());
    assert_eq!(stamps["link.json"].hash, GONE);
    // A plain file that cannot be read is still an error.
    let listed = vec![Listed { name: "x.json".into(), path: Path::new(DIR).join("x.json"), stat: Stat::default() }];
    assert!(check(&fs, &listed, &Table::new(), None, &|_| true).is_err());
}

#[test]
fn the_clock_file_has_one_name_and_goes_again() {
    let fs = folder();
    // One a failed removal left is written over, then removed.
    fs.write(&Path::new(DIR).join(CLOCK), b"left").unwrap();
    assert!(now(&fs, Path::new(DIR)).is_some());
    assert!(!fs.exists(&Path::new(DIR).join(CLOCK)));
    assert_eq!(listed(&fs).len(), 3);
    // A folder that cannot be written gives no time.
    assert!(now(&fs, Path::new("/mem/missing")).is_none());
}

#[test]
fn the_clock_is_taken_while_another_program_holds_its_file() {
    let fs = folder();
    // Something at the name that cannot be removed (another program's clock, here a folder):
    // the time is taken with a file of this call, which goes again too.
    fs.create_dir_all(&Path::new(DIR).join(CLOCK)).unwrap();
    let before = listed(&fs).len();
    assert!(now(&fs, Path::new(DIR)).is_some());
    assert_eq!(listed(&fs).len(), before);
}

#[test]
fn an_unchanged_folder_on_the_disk_needs_no_read() {
    let dir = std::env::temp_dir().join(format!("openecraft-stamps-{}-native", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let ago = SystemTime::now() - Duration::from_secs(60);
    for (name, content) in [("a.json", "alpha"), ("b.json", "bravo")] {
        std::fs::write(dir.join(name), content).unwrap();
        std::fs::File::options().write(true).open(dir.join(name)).unwrap().set_modified(ago).unwrap();
    }
    let fs = crate::fsys::Native;
    let list = || -> Vec<Listed> { fs.list(&dir).unwrap().into_iter().filter(|e| !e.stat.is_dir).map(|e| Listed { name: e.name, path: e.path, stat: e.stat }).collect() };
    let first = check(&fs, &list(), &Table::new(), now(&fs, &dir), &|_| true).unwrap();
    assert_eq!(first["a.json"].hash, hash(b"alpha"));
    // Every stamp holds against a new listing: a check reads nothing.
    let files = list();
    let res = resolution(files.iter().map(|f| &f.stat));
    assert!(files.iter().all(|f| first[&f.name].holds(&f.through(&fs).unwrap(), res)), "{first:?}");
    assert!(check(&fs, &files, &first, now(&fs, &dir), &|_| true).unwrap() == first);
    let _ = std::fs::remove_dir_all(&dir);
}
