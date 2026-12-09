//! The command that resolves a clash records the number given up on this computer, as
//! the command line does: with the record put in place for the whole process, so in a
//! test program of its own.

use openecraft_core::model::{Page, PageKind, Project};
use openecraft_core::objectid::{make, Client};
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
    // The other side registers 40 to this computer (another clone pushed it): the copy goes on as 40.
    theirs.clients.add(Client { number: 40, name: working_copy::NAME.into(), computer: one.id_in(key) });
    // The record knows the project, and another program gave ids of 40 up to 50 since.
    record.keep(key, number, 1);
    record.keep(key, 40, 50);
    working_copy::install(record, Some(Store { read: Box::new(|| None), write: Box::new(|_| Ok(())) }));
    let p = openecraft_api::Plugins::new(Vec::<String>::new());
    let run = |prj: &mut Project, args: serde_json::Value| p.run(p.command("renumber_working_copy").unwrap(), prj, args.as_object().unwrap());
    let json = |prj: &Project| serde_json::from_str::<serde_json::Value>(&prj.to_json()).unwrap();
    let page = ours.new_id();
    ours.pages.push(Page::new(page, "O", "O", PageKind::Schematic));
    // A key of another project is refused: nothing is given up there.
    let err = run(&mut ours.clone(), json!({ "theirs": json(&theirs), "base": json(&base), "computer": one.id_in(key), "project": "q" })).unwrap_err();
    assert!(err.contains("q"), "{err}");
    assert!(!working_copy::with_installed(|r| r.computer().retired.contains_key("q")).unwrap());
    // The counters passed are older than the record's: the new ids start above the record's.
    let out = run(&mut ours, json!({ "theirs": json(&theirs), "base": json(&base), "computer": one.id_in(key), "counters": { "40": 3 } })).unwrap();
    assert_eq!((out["from"].clone(), out["to"].clone()), (json!([number]), json!(40)));
    assert_eq!(out["ids"][0], json!({ "from": openecraft_core::storage::id_key(page), "to": openecraft_core::storage::id_key(make(40, 50)) }));
    assert!(working_copy::with_installed(|r| r.computer().is_retired(key, number)).unwrap());
    // A split project shares its key with the others: nothing is recorded for it.
    let (mut split, mut other) = (base.clone(), base.clone());
    split.work_as(&one, SHARED, 7);
    other.work_as(&two, SHARED, 7);
    let page = split.new_id();
    split.pages.push(Page::new(page, "S", "S", PageKind::Schematic));
    let out = run(&mut split, json!({ "theirs": json(&other), "base": json(&base), "computer": one.id_in(SHARED), "project": SHARED })).unwrap();
    assert_eq!(out["clash"], json!(true));
    assert!(!working_copy::with_installed(|r| r.computer().retired.contains_key(SHARED)).unwrap());
}
