use super::*;
use openecraft_api::params::Args;
use openecraft_core::engine::journal::Line;
use openecraft_core::engine::{ClientId, Op, Origin, PropRef, Txn, TypedOp, Value as OpValue};
use openecraft_core::fsys::MemoryFs;
use openecraft_core::model::revision::Revision;
use openecraft_core::sample::demo_project;
use serde_json::json;
use std::path::Path;

const DAY: u64 = 86_400_000;
/// 2026-12-03 00:00 UTC.
const DEC_3: u64 = 1_796_256_000_000;

fn rename(seq: u64, object: u64, page: u64, day: u64, author: &str, command: &str) -> Line {
    let op = TypedOp::SetProp { object, page, prop: PropRef::PageName, before: OpValue::Text(String::new()), after: OpValue::Text("x".into()) };
    Line::at(seq, 12, "a1b2", &Txn::new(ClientId(12), Origin::Editor, command, 0, vec![Op::Typed(op)]), DEC_3 + day * DAY + seq).by(author)
}

/// A demo project with revisions A (2026-12-03) and B (2026-12-05), and a folder whose history has
/// a change of a symbol of a page on 3, 4 and 6 December and a change of the page after it.
fn plant() -> (Project, MemoryFs, u64, u64, u64) {
    let mut prj = demo_project();
    for (name, date) in [("A", "2026-12-03"), ("B", "2026-12-05")] {
        prj.revisions.push(Revision { name: name.into(), date: date.into(), ..Revision::default() });
    }
    let at = prj.pages.iter().position(|pg| !pg.symbols.is_empty()).unwrap();
    let (page, other) = (prj.pages[at].id, prj.pages[(at + 1) % prj.pages.len()].id);
    let symbol = prj.pages[at].symbols[0].id;
    let fs = MemoryFs::default();
    let lines = [
        rename(1, symbol, page, 0, "Ann", "move"),
        rename(2, other, PROJECT, 1, "Bob", "rename_page"),
        rename(3, symbol, page, 1, "Bob", "rotate"),
        rename(4, symbol, page, 3, "Ann", "mirror"),
    ];
    journal_history::keep(&fs, Path::new("/plant"), &lines).unwrap();
    (prj, fs, page, other, symbol)
}

fn listed(prj: &Project, fs: &MemoryFs, filter: Filter) -> Listing {
    rows(&journal_history::query(fs, Path::new("/plant"), &query(prj, &filter)))
}

fn commands(l: &Listing) -> Vec<&str> {
    l.rows.iter().map(|r| r.command.as_str()).collect()
}

#[test]
fn the_audit_lists_author_time_and_change_per_object_page_and_revision() {
    let (prj, fs, page, other, symbol) = plant();
    let all = listed(&prj, &fs, Filter::default());
    assert_eq!(commands(&all), ["move", "rename_page", "rotate", "mirror"]);
    assert_eq!(all.rows[0], Row { time: all.rows[0].time.clone(), author: "Ann".into(), front_end: "editor".into(), command: "move".into(), ops: vec!["set_prop".into()], objects: vec![symbol, page] });
    assert!(all.rows[0].time.starts_with("2026-12-03"), "{}", all.rows[0].time);
    assert_eq!(commands(&listed(&prj, &fs, Filter { scope: Scope::Object(symbol), ..Filter::default() })), ["move", "rotate", "mirror"]);
    assert_eq!(commands(&listed(&prj, &fs, Filter { scope: Scope::Page(other), ..Filter::default() })), ["rename_page"]);
    assert_eq!(commands(&listed(&prj, &fs, Filter { author: " Bob ".into(), ..Filter::default() })), ["rename_page", "rotate"]);
    // Revision A: up to its day; B: from the day of A to its own.
    assert_eq!(commands(&listed(&prj, &fs, Filter { revision: Some(0), ..Filter::default() })), ["move"]);
    assert_eq!(commands(&listed(&prj, &fs, Filter { revision: Some(1), ..Filter::default() })), ["move", "rename_page", "rotate"]);
    assert_eq!(commands(&listed(&prj, &fs, Filter { scope: Scope::Object(symbol), author: "Ann".into(), revision: Some(1) })), ["move"]);
}

#[test]
fn the_audit_matches_the_answer_of_project_history() {
    let (prj, fs, page, _, symbol) = plant();
    let tool = |args: serde_json::Value| {
        let map = args.as_object().unwrap().clone();
        rows(&openecraft_api::builtin::history::query(&fs, Path::new("/plant"), &Args(&map)).unwrap())
    };
    assert_eq!(listed(&prj, &fs, Filter::default()), tool(json!({})));
    assert_eq!(listed(&prj, &fs, Filter { scope: Scope::Page(page), ..Filter::default() }), tool(json!({ "object": page })));
    assert_eq!(listed(&prj, &fs, Filter { scope: Scope::Object(symbol), author: "Bob".into(), revision: Some(1) }), tool(json!({ "object": symbol, "author": "Bob", "since": "2026-12-03", "until": "2026-12-05" })));
}

#[test]
fn a_revision_without_a_day_does_not_limit_the_time() {
    let mut prj = demo_project();
    prj.revisions.push(Revision { name: "A".into(), date: "soon".into(), ..Revision::default() });
    let q = query(&prj, &Filter { revision: Some(0), ..Filter::default() });
    assert_eq!((q.since, q.until), (None, None));
}

#[test]
fn a_change_is_shown_on_the_page_of_its_object() {
    let (prj, _, page, other, symbol) = plant();
    let index = |id: u64| prj.pages.iter().position(|pg| pg.id == id).unwrap();
    assert_eq!(target(&prj, &[symbol, page]), Some((index(page), symbol)));
    assert_eq!(target(&prj, &[other]), Some((index(other), 0)));
    assert_eq!(target(&prj, &[u64::MAX, other]), Some((index(other), 0)));
    assert_eq!(target(&prj, &[u64::MAX]), None);
}

#[test]
fn broken_segments_and_a_clean_up_are_told() {
    let l = rows(&json!({ "lines": [{ "time": "t", "ops": [{ "create": { "objects": [5, 0], "of": null } }, { "create": { "objects": [5, 0] } }] }], "matched": 3, "broken": [{}], "cleaned_before": "2026-11-01" }));
    assert_eq!((l.matched, l.broken, l.cleaned_before.as_deref()), (3, 1, Some("2026-11-01")));
    assert_eq!((l.rows[0].ops.clone(), l.rows[0].objects.clone()), (vec!["create".to_string()], vec![5]));
}

#[test]
fn a_right_click_on_a_change_shows_its_object() {
    use crate::test_steps::{choose, row_menu};
    use openecraft_core::store::{layout, ProjectFolder};
    let dir = std::env::temp_dir().join(format!("openecraft-history-pane-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (mut prj, _, page, other, symbol) = plant();
    prj.info.id = Project::new_with_id().info.id;
    ProjectFolder::create(&dir.join("plant"), &prj).unwrap();
    let manifest = std::fs::read_dir(dir.join("plant")).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap();
    let mut s = Session::new(Project::default(), None);
    s.replace(ProjectFolder::open(&manifest).unwrap().load().unwrap().project, Some(manifest.display().to_string()), None);
    let lines = [rename(1, symbol, page, 0, "Ann", "move"), rename(2, other, PROJECT, 1, "Bob", "rename_page"), rename(3, u64::MAX, PROJECT, 2, "Bob", "delete")];
    journal_history::keep(&*s.file_system(), &dir.join("plant"), &lines).unwrap();
    let wanted = target(&s.prj, &[symbol, page]);
    let (mut st, ctx) = (HistoryUi::default(), egui::Context::default());
    let mut pane = |ui: &mut egui::Ui| history_pane(&mut s, &mut st, None, ui);
    assert!(row_menu(&ctx, "move", 0, &mut pane).iter().any(|t| t == "Show"));
    let jumps: Vec<_> = choose(&ctx, "Show", &mut pane).into_iter().filter_map(|out| out.jump).collect();
    assert_eq!(jumps, [wanted.unwrap()]);
    assert!(!row_menu(&ctx, "delete", 0, &mut pane).iter().any(|t| t == "Show"), "its object is gone");
    let _ = std::fs::remove_dir_all(&dir);
}
