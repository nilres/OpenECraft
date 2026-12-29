use super::*;
use crate::engine::replay::LeftOut;
use crate::engine::{PropRef, TypedOp, Value};
use crate::fsys::MemoryFs;
use crate::sample::demo_project;

fn conflicts() -> Vec<Conflict> {
    let p = demo_project();
    let op = |name: &str| TypedOp::set(&p, p.pages[0].id, PropRef::PageName, Value::Text(name.into())).unwrap();
    let step = LeftOut { command: "rename_page".into(), author: "anna".into(), reason: "Released".into(), ops: vec![op("Step")] };
    vec![Conflict { seq: 3, target: p.pages[0].id.to_string(), property: "PageName".into(), ours: None, line: op("Ours"), step: None, program: false }, Conflict::left_out(4, 0, op("Step"), step)]
}

#[test]
fn the_conflicts_come_back_and_the_file_goes_with_the_last() {
    let (fs, dir) = (MemoryFs::new(), Path::new("/p"));
    assert_eq!(read(&fs, dir), Ok(Vec::new()));
    settle(&fs, dir, &conflicts(), &[]).unwrap();
    add(&fs, dir, &conflicts()).unwrap();
    assert_eq!(read(&fs, dir), Ok(conflicts()));
    settle(&fs, dir, &conflicts(), &[]).unwrap();
    assert!(!fs.exists(&dir.join(FILE)));
}

#[test]
fn no_version_takes_the_file_for_a_part_of_the_journal() {
    let (fs, dir) = (MemoryFs::new(), Path::new("/p"));
    add(&fs, dir, &conflicts()).unwrap();
    let read = crate::store::journal::segments(&fs, dir).unwrap();
    assert!(read.segments.is_empty() && read.unreadable.is_empty());
}

#[test]
fn a_file_that_cannot_be_read_is_an_error_and_is_kept() {
    let (fs, dir) = (MemoryFs::new(), Path::new("/p"));
    fs.create_dir_all(&dir.join("journal")).unwrap();
    fs.write(&dir.join(FILE), b"{ half").unwrap();
    assert!(read(&fs, dir).is_err());
    add(&fs, dir, &conflicts()).unwrap();
    assert_eq!(read(&fs, dir), Ok(conflicts()));
    assert_eq!(fs.read(&dir.join(DAMAGED)).unwrap(), b"{ half");
}
