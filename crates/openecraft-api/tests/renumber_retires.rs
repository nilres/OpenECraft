//! The command that resolves a clash records the number given up on this computer, as
//! the command line does: with the record put in place for the whole process, so in a
//! test program of its own.

use openecraft_core::model::{Page, PageKind, Project};
use openecraft_core::working_copy::{self, Computer, Store, SHARED};
use serde_json::json;

#[test]
fn the_command_records_the_number_given_up() {
    let key = "p";
    let (one, two) = (Computer::new(|| 1), Computer::new(|| 2));
    let mut record = one.clone();
    let base = openecraft_core::sample::demo_project();
    let (mut ours, mut theirs) = (base.clone(), base.clone());
    ours.work_as(&one, key, 7);
    theirs.work_as(&two, key, 7);
    let number = ours.client;
    // The record knows the project by a counter it kept.
    record.keep(key, number, 1);
    working_copy::install(record, Some(Store { read: Box::new(|| None), write: Box::new(|_| Ok(())) }));
    let p = openecraft_api::Plugins::new(Vec::<String>::new());
    let run = |prj: &mut Project, args: serde_json::Value| p.run(p.command("renumber_working_copy").unwrap(), prj, args.as_object().unwrap());
    let json = |prj: &Project| serde_json::from_str::<serde_json::Value>(&prj.to_json()).unwrap();
    let page = ours.new_id();
    ours.pages.push(Page::new(page, "O", "O", PageKind::Schematic));
    let split = ours.clone();
    let out = run(&mut ours, json!({ "theirs": json(&theirs), "base": json(&base), "computer": one.id_in(key) })).unwrap();
    assert_eq!(out["from"], json!([number]));
    assert_eq!(out["ids"][0]["from"], json!(openecraft_core::storage::id_key(page)));
    assert!(working_copy::with_installed(|r| r.computer().is_retired(key, number)).unwrap());
    // A split project shares its key with the others: nothing is recorded for it.
    let mut split = split;
    run(&mut split, json!({ "theirs": json(&theirs), "base": json(&base), "computer": one.id_in(key), "project": SHARED })).unwrap();
    assert!(!working_copy::with_installed(|r| r.computer().retired.contains_key(SHARED)).unwrap());
}
