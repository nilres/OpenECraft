#![allow(unused_imports)]
use openecraft_core::model::released::*;
// uses of the module
use openecraft_core::model::Project;
use openecraft_i18n::tr_fmt;
use std::cell::RefCell;
use openecraft_core::model::subproject::Child;
use openecraft_core::sample::demo_project;

fn locked_demo() -> Project {
    let mut prj = demo_project();
    for pg in prj.pages.iter_mut().take(3) {
        pg.locked = true;
    }
    prj
}

#[test]
fn the_refusal_lists_the_locked_pages_in_page_order_and_keeps_held_pages_apart() {
    let mut prj = locked_demo();
    let ids: Vec<u64> = prj.pages.iter().map(|p| p.id).collect();
    prj.subprojects.children.push(Child { name: "sub".into(), pages: vec![ids[1]], out: true, ..Default::default() });
    // Out of order, with a page that is not locked.
    let r = Refusal::of(&prj, [ids[2], ids[0], ids[1], ids[3]]);
    assert_eq!(r.pages, [ids[0], ids[2]]);
    assert_eq!(r.names, [prj.pages[0].name.clone(), prj.pages[2].name.clone()]);
    assert_eq!(r.held, [(prj.pages[1].name.clone(), "sub".to_string())]);
    assert!(!r.can_start_revision());
    assert!(r.message().contains("subproject sub"), "{}", r.message());
    let free = Refusal::of(&prj, [ids[0], ids[2], ids[3]]);
    assert!(free.can_start_revision() && free.held.is_empty());
    assert!(Refusal::of(&prj, [ids[3]]).is_empty());
}

#[test]
fn a_subproject_that_is_back_holds_nothing() {
    let mut prj = locked_demo();
    let id = prj.pages[0].id;
    prj.subprojects.children.push(Child { name: "sub".into(), pages: vec![id], out: false, ..Default::default() });
    assert_eq!(prj.subproject_holding(id), None);
    assert!(Refusal::of(&prj, [id]).can_start_revision());
}

#[test]
fn the_message_names_the_pages_and_only_the_command_line_names_the_parameter_and_gives_the_refusal_back_once() {
    clear();
    let prj = locked_demo();
    let refusal = Refusal::of(&prj, prj.pages.iter().map(|p| p.id));
    let message = refusal.clone().refuse();
    assert!(!message.contains("start_revision") && refusal.names.iter().all(|n| message.contains(n.as_str())), "{message}");
    let command = refusal.command_message();
    assert!(command.contains("start_revision") && refusal.names.iter().all(|n| command.contains(n.as_str())), "{command}");
    assert_eq!(take("another error"), None);
    // The wrong text took it away: no refusal outlives its error.
    assert_eq!(take(&message), None);
    refusal.clone().refuse();
    assert_eq!(take(&message), Some(refusal));
    assert_eq!(take(&message), None);
}
