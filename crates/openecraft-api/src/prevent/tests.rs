use super::*;
use crate::{Info, Origin, Plugin, Plugins, Registry, Text};
use openecraft_core::history::History;
use openecraft_core::issue::Severity;
use openecraft_core::model::checks::Level;
use openecraft_core::sample::demo_project;
use serde_json::{json, Map, Value};

/// A check that finds every function whose tag ends in 9.
struct Nines;

impl Plugin for Nines {
    fn info(&self) -> Info {
        Info { id: "nines".into(), name: Text::Borrowed("Nines"), version: "1".into(), description: Text::Borrowed("") }
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        reg.check("nine_tags", "Nines", |prj, _| {
            let found = prj.pages.iter().enumerate().flat_map(|(pg, page)| page.symbols.iter().filter(|s| s.tag.ends_with('9')).map(move |s| Issue::plain(Severity::Error, format!("{} ends in 9", s.tag), Some((pg, s.id)))));
            Ok(found.collect())
        });
        Ok(())
    }
}

fn go(p: &Plugins, h: &mut History, prj: &mut Project, name: &str, a: Value) -> Result<Value, String> {
    let a: Map<String, Value> = a.as_object().unwrap().clone();
    p.run_txn(p.command(name).unwrap(), h, prj, openecraft_core::engine::Origin::Mcp, true, &a).map(|(v, _)| v)
}

/// Two device tags of the demo project that do not end in 9, with the page of the first.
fn tags(prj: &Project) -> (String, String, String) {
    let mut tags: Vec<String> = prj.pages.iter().flat_map(|pg| &pg.symbols).map(|s| s.tag.clone()).filter(|t| !t.is_empty() && !t.ends_with('9')).collect();
    tags.sort();
    tags.dedup();
    let page = prj.pages.iter().find(|pg| pg.symbols.iter().any(|s| s.tag == tags[0])).unwrap().name.clone();
    (tags[0].clone(), tags[1].clone(), page)
}

#[test]
fn a_kind_set_to_prevent_refuses_an_edit_that_makes_it_and_names_page_and_tag() {
    let mut p = Plugins::new(Vec::<String>::new());
    p.add(&Nines, Origin::BuiltIn).unwrap();
    let mut prj = demo_project();
    let mut h = History::new(&prj);
    let (a, b, page) = tags(&prj);
    let shown = go(&p, &mut h, &mut prj, "set_message_type", json!({ "code": "nine_tags", "type": "prevent" })).unwrap();
    assert_eq!(shown["types"], json!({ "nine_tags": "prevent" }));
    let (before, steps) = (prj.clone(), h.undo_steps());
    let e = go(&p, &mut h, &mut prj, "rename_device", json!({ "tag": a, "new_tag": format!("{a}9") })).unwrap_err();
    assert!(e.contains(&format!("{a}9")) && e.contains(&format!("page {page}")), "{e}");
    assert_eq!(crate::kind_of(&e), crate::ErrorKind::Conflict);
    assert!(prj == before && h.undo_steps() == steps, "the step is never written");
    // An edit that makes no such message passes.
    go(&p, &mut h, &mut prj, "rename_device", json!({ "tag": b, "new_tag": format!("{b}X") })).unwrap();
    assert_eq!(h.undo_steps(), steps + 1);
}

/// The runs of the check of [`Counted`] and whether each had the 3D routing searched.
static RUNS: std::sync::Mutex<Vec<bool>> = std::sync::Mutex::new(Vec::new());

/// A check that finds nothing and notes its runs in [`RUNS`].
struct Counted;

impl Plugin for Counted {
    fn info(&self) -> Info {
        Info { id: "counted".into(), name: Text::Borrowed("Counted"), version: "1".into(), description: Text::Borrowed("") }
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        reg.check("counted_runs", "Counted", |_, an| {
            RUNS.lock().unwrap().push(!an.routes_pending);
            Ok(Vec::new())
        });
        Ok(())
    }
}

#[test]
fn a_command_runs_the_guarding_checks_once_and_searches_no_routing() {
    let mut p = Plugins::new(Vec::<String>::new());
    p.add(&Counted, Origin::BuiltIn).unwrap();
    let mut prj = demo_project();
    let mut h = History::new(&prj);
    let (a, _, _) = tags(&prj);
    go(&p, &mut h, &mut prj, "set_message_type", json!({ "code": "counted_runs", "type": "prevent" })).unwrap();
    RUNS.lock().unwrap().clear();
    go(&p, &mut h, &mut prj, "rename_device", json!({ "tag": a, "new_tag": format!("{a}X") })).unwrap();
    assert_eq!(*RUNS.lock().unwrap(), vec![false], "one run on the project after the step, without a routing search");
}

#[test]
fn messages_already_there_block_no_other_edit() {
    let mut p = Plugins::new(Vec::<String>::new());
    p.add(&Nines, Origin::BuiltIn).unwrap();
    let mut prj = demo_project();
    let mut h = History::new(&prj);
    let (a, b, _) = tags(&prj);
    go(&p, &mut h, &mut prj, "rename_device", json!({ "tag": a, "new_tag": format!("{a}9") })).unwrap();
    go(&p, &mut h, &mut prj, "set_message_type", json!({ "code": "nine_tags", "type": "prevent" })).unwrap();
    go(&p, &mut h, &mut prj, "rename_device", json!({ "tag": b, "new_tag": format!("{b}X") })).unwrap();
    // Offline again: the edit passes.
    go(&p, &mut h, &mut prj, "set_message_type", json!({ "code": "nine_tags", "type": "default" })).unwrap();
    go(&p, &mut h, &mut prj, "rename_device", json!({ "tag": format!("{b}X"), "new_tag": format!("{b}9") })).unwrap();
}

#[test]
fn none_is_the_level_off_and_unknown_types_are_refused() {
    let p = Plugins::new(Vec::<String>::new());
    let mut prj = demo_project();
    let mut h = History::new(&prj);
    let shown = go(&p, &mut h, &mut prj, "set_message_type", json!({ "code": "devices.3f9a1c", "type": "none" })).unwrap();
    assert_eq!(shown["types"], json!({}));
    assert_eq!(prj.check_settings.level("devices.3f9a1c"), Some(Level::Off));
    let e = go(&p, &mut h, &mut prj, "set_message_type", json!({ "code": "devices.3f9a1c", "type": "sometimes" })).unwrap_err();
    assert_eq!(crate::kind_of(&e), crate::ErrorKind::NotFound);
    assert!(go(&p, &mut h, &mut prj, "set_message_type", json!({ "code": "Not a code", "type": "online" })).is_err());
    h.undo(&mut prj);
    assert_eq!(prj.check_settings.level("devices.3f9a1c"), None, "one undo step");
}
