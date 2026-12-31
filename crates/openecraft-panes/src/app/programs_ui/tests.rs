use super::super::testkit::click;
use super::*;
use crate::assistant::programs::{Asker, Program, Programs};
use openecraft_core::model::Project;
use serde_json::json;

#[test]
fn a_new_script_is_run_previewed_and_deleted_from_the_pane() {
    let plugins = Plugins::new(Vec::<String>::new());
    let mut st = ProgramsUi::default();
    let ctx = egui::Context::default();
    assert_eq!(click(&ctx, "New script", egui::Modifiers::NONE, &mut |ui| programs_pane(&plugins, &mut st, false, ui)), None);
    assert_eq!((st.list.len(), st.at), (1, 0));
    st.add();
    assert_ne!(st.list[0].name, st.list[1].name);
    let code = st.list[1].code.clone();
    assert_eq!(click(&ctx, "Preview", egui::Modifiers::NONE, &mut |ui| programs_pane(&plugins, &mut st, false, ui)), Some(Ask::Run { code: code.clone(), dry_run: true }));
    assert_eq!(click(&ctx, "Run", egui::Modifiers::NONE, &mut |ui| programs_pane(&plugins, &mut st, false, ui)), Some(Ask::Run { code, dry_run: false }));
    assert_eq!(click(&ctx, "Stop", egui::Modifiers::NONE, &mut |ui| programs_pane(&plugins, &mut st, true, ui)), Some(Ask::Stop));
    st.delete();
    st.delete();
    assert!(st.list.is_empty() && st.at == 0);
}

#[test]
fn the_report_lists_what_was_printed_returned_and_changed() {
    let value = json!({ "logs": ["a", "b"], "result": 3, "changes": [{ "kind": "changed", "object": "device", "name": "-K1", "property": "tag", "old": "-K1", "new": "-K7" }] });
    assert_eq!(report(&value), ["a", "b", "3", "changed device -K1: tag -K1 › -K7"]);
}

/// Runs `code` as the pane does and gives its end.
fn ran(prj: &Project, code: &str, dry_run: bool) -> crate::assistant::programs::Ran {
    let ctx = egui::Context::default();
    let mut programs = Programs::default();
    programs.push(Program { from: Asker::User, project: 1, code: code.into(), dry_run });
    assert!(programs.of_user() && !programs.of_chat());
    programs.start(&ctx, Plugins::new(Vec::<String>::new()), prj.clone(), 7, |_| true);
    for _ in 0..24_000 {
        if let Some((from, ran)) = programs.take() {
            assert!(matches!(from, Asker::User));
            return ran;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("the program does not end");
}

const RENAME: &str = "for (const [from, to] of [['-K1', '-K71'], ['-Q1', '-Q71']]) { oec.rename_device({ tag: from, new_tag: to }); }";

#[test]
fn a_script_changes_several_devices_and_a_preview_or_an_error_changes_nothing() {
    let prj = openecraft_core::sample::demo_project();
    let (value, made) = ran(&prj, RENAME, false).result.unwrap();
    let next = made.expect("it changed the project").next;
    assert!(value["changes_count"].as_u64().unwrap() > 0);
    assert!(next.all_tags().contains(&"-K71".to_string()) && next.all_tags().contains(&"-Q71".to_string()));
    let (value, made) = ran(&prj, RENAME, true).result.unwrap();
    assert!(made.is_none() && value["dry_run"] == true && !report(&value).is_empty());
    let failed = ran(&prj, &format!("{RENAME} oec.rename_device({{ tag: '-NOPE1', new_tag: '-X1' }});"), false);
    assert!(failed.result.is_err());
}

#[test]
fn stopping_the_assistant_leaves_the_script_of_the_user() {
    let mut programs = Programs::default();
    programs.push(Program { from: Asker::User, project: 1, code: "1".into(), dry_run: true });
    programs.push(Program { from: Asker::Chat, project: 1, code: "2".into(), dry_run: true });
    programs.stop_chat();
    assert!(programs.of_user() && !programs.of_chat());
}
