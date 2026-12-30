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
    fs.write(&dir.join(FILE), b"{ another").unwrap();
    add(&fs, dir, &conflicts()).unwrap();
    assert_eq!(fs.read(&dir.join("journal/undecided.damaged.json")).unwrap(), b"{ half");
    assert_eq!(fs.read(&dir.join("journal/undecided.damaged-2.json")).unwrap(), b"{ another");
}

/// A change of an object that holds a number too large from its file waits too, and does not spoil the file.
#[test]
fn a_conflict_with_a_number_too_large_comes_back() {
    let (fs, dir) = (MemoryFs::new(), Path::new("/p"));
    let mut before = demo_project();
    let line = crate::parts::Prim2d::Line { a: [0.0; 2], b: [1.0, f32::INFINITY] };
    before.parts[0].model_2d = Some(crate::parts::Shared::new(crate::parts::Model2d { prims: vec![line], ..Default::default() }));
    let mut after = before.clone();
    after.parts[0].width = 99.0;
    let ops = crate::engine::diff(&before, &after);
    assert_eq!(ops.len(), 1);
    let step = LeftOut { command: "set_part".into(), author: String::new(), reason: "Released".into(), ops: ops.clone() };
    let value = Conflict { seq: 3, target: "part".into(), property: "width".into(), ours: None, line: ops[0].clone(), step: None, program: false };
    let found = [conflicts(), vec![value, Conflict::left_out(4, 1, ops[0].clone(), step)]].concat();
    add(&fs, dir, &found).unwrap();
    assert_eq!(read(&fs, dir), Ok(found.clone()));
    add(&fs, dir, &found).unwrap();
    assert_eq!(read(&fs, dir).unwrap().len(), 4, "known again");
}
