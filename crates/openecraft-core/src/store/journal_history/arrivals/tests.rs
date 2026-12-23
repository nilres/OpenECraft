use super::*;
use crate::fsys::MemoryFs;

fn dir() -> &'static Path {
    Path::new("/plant")
}

/// Writes `len` bytes as the segment `name` (`client/name`), as git does.
fn put(fs: &MemoryFs, name: &str, len: usize) {
    let path = dir().join(DIR).join(name);
    fs.create_dir_all(path.parent().unwrap()).unwrap();
    fs.write(&path, &vec![b'x'; len]).unwrap();
}

#[test]
fn a_segment_that_grew_with_a_merge_came_from_where_it_was_known() {
    let fs = MemoryFs::default();
    put(&fs, "14/a.jsonl", 10);
    put(&fs, "12/own.jsonl", 10);
    note(&fs, dir(), 12);
    assert_eq!(read(&fs, dir()).before("14/a.jsonl", 10), None, "known from the beginning");
    journal::write_seq(&fs, dir(), 3).unwrap();
    put(&fs, "14/a.jsonl", 25);
    put(&fs, "12/own.jsonl", 25);
    note(&fs, dir(), 12);
    journal::write_seq(&fs, dir(), 9).unwrap();
    put(&fs, "14/a.jsonl", 40);
    note(&fs, dir(), 12);
    let arrivals = read(&fs, dir());
    assert_eq!([10, 25, 40].map(|end| arrivals.before("14/a.jsonl", end)), [None, Some(3), Some(9)]);
    assert_eq!(arrivals.before("12/own.jsonl", 25), None, "the own client's lines are its own steps");
    // Gone with a clean-up or another branch, and back again: it comes anew.
    fs.remove_file(&dir().join("history/14/a.jsonl")).unwrap();
    note(&fs, dir(), 12);
    assert_eq!(read(&fs, dir()).before("14/a.jsonl", 40), None);
    put(&fs, "14/a.jsonl", 40);
    note(&fs, dir(), 12);
    assert_eq!(read(&fs, dir()).before("14/a.jsonl", 5), Some(9));
}

#[test]
fn a_damaged_note_or_another_own_client_starts_anew() {
    let fs = MemoryFs::default();
    put(&fs, "14/a.jsonl", 10);
    note(&fs, dir(), 12);
    put(&fs, "14/b.jsonl", 10);
    note(&fs, dir(), 13);
    assert_eq!(read(&fs, dir()).before("14/b.jsonl", 10), None);
    fs.write(&dir().join(journal::DIR).join(FILE), b"{").unwrap();
    assert_eq!(read(&fs, dir()), Arrivals::default());
}

#[test]
fn the_first_other_client_of_a_folder_comes_with_a_merge() {
    let fs = MemoryFs::default();
    note(&fs, dir(), 12);
    journal::write_seq(&fs, dir(), 2).unwrap();
    put(&fs, "14/a.jsonl", 10);
    note(&fs, dir(), 12);
    assert_eq!(read(&fs, dir()).before("14/a.jsonl", 10), Some(2));
}
