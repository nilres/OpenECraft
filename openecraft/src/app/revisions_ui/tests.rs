use super::*;
use super::super::test_steps::project;
// uses of the module
use crate::session::Session;
use openecraft_core::model::revision_style::MarkerLook;
use openecraft_core::model::Project;
use openecraft_core::revision::{self, Status};
use openecraft_i18n::tr_fmt;

#[test]
fn the_pane_fills_the_new_revision_form_without_writing() {
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let rev = session.history.rev;
    let mut st = RevisionsUi::default();
    let mut marks = false;
    let mut out = RevisionsOut::default();
    let ctx = egui::Context::default();
    ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900., 700.))), ..Default::default() }, |ui| {
        out = revisions_pane(&mut session, &mut st, "tester", &mut marks, ui);
    })
    .drop_without_applying_deltas();
    assert!(out.notice.is_none() && out.jump.is_none() && !out.overview);
    assert_eq!(st.name, revision::next_name(&session.prj));
    assert_eq!(session.history.rev, rev);
}

/// The demo, and the demo as an old file has it, with the page ids 0.
fn projects() -> [Project; 2] {
    let mut old = openecraft_core::sample::demo_project();
    old.pages.iter_mut().for_each(|pg| pg.id = 0);
    [openecraft_core::sample::demo_project(), old]
}

/// Makes `name` the approver, as a finished edit.
fn approver(session: &mut Session, name: &str) {
    open_workflow(session, revision::Workflow { approvers: vec![name.into()], ..Default::default() });
    session.commit(true);
}

/// Runs `step`, checks that it wrote one undo step that takes the project back exactly, and redoes it.
fn one_step(session: &mut Session, st: &mut RevisionsUi, user: &str, step: Step) -> Option<Result<String, String>> {
    let before = project(session);
    let rev = session.history.rev;
    let notice = revisions_step(session, st, user, step);
    let after = project(session);
    assert_ne!(after, before, "the step changed the project");
    assert_eq!(session.history.rev, rev + 1, "one undo step");
    session.undo();
    assert_eq!(project(session), before);
    session.redo();
    assert_eq!(project(session), after);
    notice
}

#[test]
fn a_revision_without_workflow_is_released_in_one_step() {
    for prj in projects() {
        let mut session = Session::new(prj, None);
        let mut st = RevisionsUi { name: "Z".into(), date: "2026-01-02".into(), author: "me".into(), description: "first".into(), lock: true, ..Default::default() };
        let notice = one_step(&mut session, &mut st, "tester", Step::Create);
        assert_eq!(notice, Some(Ok(tr_fmt!("Revision {} created", "Z"))));
        let r = session.prj.revisions.last().unwrap();
        assert_eq!((r.name.as_str(), r.state), ("Z", revision::State::Released));
        assert_eq!(session.prj.info.revision, "Z");
        assert!(!r.project.is_default());
        assert!(session.prj.pages.iter().all(|p| p.locked));
        assert!(st.name.is_empty() && st.description.is_empty());
    }
}

/// A release copies the project: with a number no file can hold it is refused, for a person too, and names what to correct.
/// No acceptance of the message of a check gets past it.
#[test]
fn nothing_is_released_over_a_number_that_is_not_finite() {
    let set: [fn(&mut openecraft_core::model::Project); 3] = [|p| p.electrical.supply.voltage = f32::INFINITY, |p| p.parts[0].width = f32::INFINITY, |p| p.pages[1].symbols[0].pos.x = f32::NAN];
    for set in set {
        let mut prj = openecraft_core::sample::demo_project();
        set(&mut prj);
        let mut session = Session::new(prj, None);
        session.commit(true);
        let _ = session.take_notes();
        let (revisions, steps) = (session.prj.revisions.len(), session.history.undo_steps());
        let mut st = RevisionsUi { name: "Z".into(), date: "2026-01-02".into(), author: "me".into(), lock: true, ..Default::default() };
        let told = revisions_step(&mut session, &mut st, "tester", Step::Create);
        session.commit(true);
        let told = format!("{told:?}{:?}", session.take_notes());
        assert!(told.contains("finite number"), "{told}");
        assert_eq!((session.prj.revisions.len(), session.history.undo_steps()), (revisions, steps));
        assert!(session.prj.pages.iter().all(|p| !p.locked));
    }
}

#[test]
fn the_approval_workflow_takes_one_step_per_action() {
    for prj in projects() {
        let mut session = Session::new(prj, None);
        let mut st = RevisionsUi { name: "Z".into(), ..Default::default() };
        let (start, rev) = (project(&session), session.history.rev);
        // Typing the approver is an open edit; the button commits it as a step of its own first.
        for typed in ["A", "An", "Ann"] {
            open_workflow(&mut session, revision::Workflow { approvers: vec![typed.into()], ..Default::default() });
        }
        assert_eq!(revisions_step(&mut session, &mut st, "Ann", Step::Create), Some(Ok(tr_fmt!("Draft of revision {} created", "Z"))));
        assert_eq!(session.history.rev, rev + 2);
        session.undo();
        assert!(revision::open_revision(&session.prj).is_none());
        assert_eq!(session.prj.workflow.approvers, ["Ann"]);
        session.undo();
        assert_eq!(project(&session), start);
        session.redo();
        session.redo();
        let i = revision::open_revision(&session.prj).unwrap();
        assert_eq!(revision::status(&session.prj, i), Status::Draft);
        one_step(&mut session, &mut st, "Ann", Step::Revision(i, Action::Submit)).unwrap().unwrap();
        assert_eq!(revision::status(&session.prj, i), Status::InReview);
        one_step(&mut session, &mut st, "Ann", Step::Revision(i, Action::Withdraw)).unwrap().unwrap();
        assert_eq!(revision::status(&session.prj, i), Status::Draft);
        one_step(&mut session, &mut st, "Ann", Step::Revision(i, Action::Submit)).unwrap().unwrap();
        st.note = " fine ".into();
        let notice = one_step(&mut session, &mut st, "Ann", Step::Revision(i, Action::Decide(true)));
        assert_eq!(notice, Some(Ok(tr_fmt!("Revision {} approved by {}", "Z", "Ann"))));
        assert_eq!(revision::decisions(&session.prj, i)[0].note, "fine");
        assert_eq!(revision::status(&session.prj, i), Status::Approved);
        st.lock = true;
        one_step(&mut session, &mut st, "Ann", Step::Revision(i, Action::Release)).unwrap().unwrap();
        assert_eq!(revision::status(&session.prj, i), Status::Released);
        assert!(session.prj.pages.iter().all(|p| p.locked));
    }
}

#[test]
fn a_refused_step_changes_nothing() {
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let mut st = RevisionsUi { name: "Z".into(), ..Default::default() };
    approver(&mut session, "Ann");
    revisions_step(&mut session, &mut st, "Ann", Step::Create);
    let i = revision::open_revision(&session.prj).unwrap();
    revisions_step(&mut session, &mut st, "Ann", Step::Revision(i, Action::Submit));
    let (before, rev) = (project(&session), session.history.rev);
    st.note = "later".into();
    let notice = revisions_step(&mut session, &mut st, "Bob", Step::Revision(i, Action::Decide(true)));
    assert_eq!(notice, Some(Err(tr_fmt!("{} is not an approver of this project", "Bob"))));
    assert_eq!(st.note, "later", "the note stays for another try");
    assert!(matches!(revisions_step(&mut session, &mut st, "Ann", Step::Revision(i, Action::Release)), Some(Err(_))));
    assert_eq!((project(&session), session.history.rev), (before, rev));
    // Discarding the draft is one step that removes it.
    one_step(&mut session, &mut st, "Ann", Step::Revision(i, Action::Discard)).unwrap().unwrap();
    assert!(session.prj.revisions.get(i).is_none());
}

#[test]
fn locking_pages_is_one_step() {
    let mut repeated = false;
    for prj in projects() {
        let mut session = Session::new(prj, None);
        let ids: std::collections::BTreeSet<u64> = session.prj.pages.iter().map(|p| p.id).collect();
        repeated |= ids.len() < session.prj.pages.len();
        let mut st = RevisionsUi::default();
        assert!(session.prj.pages.len() > 1 && session.prj.pages.iter().all(|p| !p.locked));
        one_step(&mut session, &mut st, "tester", Step::LockPage(1, true));
        assert!(session.prj.pages[1].locked && !session.prj.pages[0].locked);
        one_step(&mut session, &mut st, "tester", Step::LockAll(true));
        assert!(session.prj.pages.iter().all(|p| p.locked));
        one_step(&mut session, &mut st, "tester", Step::LockAll(false));
        assert!(session.prj.pages.iter().all(|p| !p.locked));
        // Nothing to change: no step.
        let rev = session.history.rev;
        revisions_step(&mut session, &mut st, "tester", Step::LockAll(false));
        assert_eq!(session.history.rev, rev);
    }
    assert!(repeated, "the old file keeps its repeated page ids");
}

#[test]
fn a_decision_after_an_open_edit_is_recorded() {
    use openecraft_core::engine::{Op, PropRef, TypedOp, Value};
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let mut st = RevisionsUi { name: "Z".into(), ..Default::default() };
    approver(&mut session, "Ann");
    revisions_step(&mut session, &mut st, "Ann", Step::Create);
    let i = revision::open_revision(&session.prj).unwrap();
    revisions_step(&mut session, &mut st, "Ann", Step::Revision(i, Action::Submit));
    // An edit still open that names a new device: the commit before the decision gives it an id.
    let id = session.prj.pages.iter().flat_map(|pg| &pg.symbols).find(|x| !x.tag.is_empty()).unwrap().id;
    let op = TypedOp::set(&session.prj, id, PropRef::SymbolTag, Value::Text("-QNEW99".into())).unwrap();
    session.apply_ops(vec![Op::Typed(op)]).unwrap();
    st.note = "fine".into();
    let notice = revisions_step(&mut session, &mut st, "Ann", Step::Revision(i, Action::Decide(true)));
    assert_eq!(notice, Some(Ok(tr_fmt!("Revision {} approved by {}", "Z", "Ann"))));
    assert_eq!(revision::decisions(&session.prj, i)[0].note, "fine");
    assert!(st.note.is_empty());
    // The decision is a step of its own after the edit.
    session.undo();
    assert!(revision::decisions(&session.prj, i).is_empty());
    assert!(session.prj.all_tags().iter().any(|t| t == "-QNEW99"));
}

#[test]
fn the_style_and_the_revision_the_changes_are_marked_since_are_chosen_in_one_step_each() {
    let mut prj = openecraft_core::sample::demo_project();
    revision::create(&mut prj, "A", "2026-12-18", "ann", "first", false);
    revision::create(&mut prj, "B", "2026-12-19", "ann", "second", false);
    let was = prj.clone();
    prj.revision_marking.styles.push(openecraft_core::model::revision_style::RevisionStyle { name: "Red".into(), ..Default::default() });
    prj.sync_library_ids(&was);
    let mut session = Session::new(prj, None);
    let mut st = RevisionsUi::default();
    assert_eq!(one_step(&mut session, &mut st, "tester", Step::Style("Red".into())), None);
    assert_eq!(session.prj.revision_style().name, "Red");
    assert_eq!(one_step(&mut session, &mut st, "tester", Step::Since("A".into())), None);
    assert_eq!(revision::marked_index(&session.prj), Some(0));
    assert_eq!(one_step(&mut session, &mut st, "tester", Step::Style(String::new())), None);
    assert_eq!(session.prj.revision_style().name, "");
}

/// The pane lists the styles of every standard: one General does not have is chosen too.
#[test]
fn a_style_only_a_standard_has_is_chosen() {
    let mut prj = openecraft_core::sample::demo_project();
    let style = openecraft_core::model::revision_style::RevisionStyle { name: "Client".into(), ..Default::default() };
    prj.standards.order = vec!["acme".into()];
    prj.standards.libraries.entry("acme".into()).or_default().revision_style.push(style);
    let mut session = Session::new(prj, None);
    let mut st = RevisionsUi::default();
    assert_eq!(one_step(&mut session, &mut st, "tester", Step::Style("Client".into())), None);
    assert_eq!(session.prj.revision_style().name, "Client");
}

#[test]
fn the_numbering_scheme_is_chosen_in_one_step_and_a_typed_index_off_its_sequence_is_warned_about_once() {
    use openecraft_core::model::revision_index::{Element, IndexScheme};
    let mut prj = openecraft_core::sample::demo_project();
    let was = prj.clone();
    prj.revision_marking.index_schemes.push(IndexScheme { name: "AKS".into(), elements: vec![Element::Counter { characters: "AKS".into(), width: 0, filler: String::new() }], ..Default::default() });
    prj.sync_library_ids(&was);
    revision::create(&mut prj, "A", "2026-12-20", "ann", "", false);
    let mut session = Session::new(prj, None);
    let mut st = RevisionsUi { name: "typed".into(), ..Default::default() };
    assert_eq!(one_step(&mut session, &mut st, "tester", Step::IndexScheme("AKS".into())), None);
    assert_eq!(session.prj.revision_index_scheme().unwrap().name, "AKS");
    assert!(st.name.is_empty(), "the form takes the index the scheme suggests");
    assert_eq!(revision::next_name(&session.prj), "K");
    // S instead of K: warned the first time, created the second.
    st.name = "S".into();
    assert!(!confirm_index(&session.prj, &mut st));
    assert_eq!(st.warned, "S");
    assert!(confirm_index(&session.prj, &mut st));
    st.name = "K".into();
    assert!(confirm_index(&session.prj, &mut st), "the suggestion needs no warning");
    assert_eq!(one_step(&mut session, &mut st, "tester", Step::IndexScheme(String::new())), None);
    assert!(session.prj.revision_index_scheme().is_none());
    st.name = "S".into();
    assert!(confirm_index(&session.prj, &mut st), "no warning without a scheme");
}

/// #1362: a released revision is corrected and deleted in the pane, each as one undo step.
#[test]
fn a_released_revision_is_edited_and_deleted_in_one_step_each() {
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let mut st = RevisionsUi::default();
    for name in ["A", "B"] {
        st.name = name.into();
        one_step(&mut session, &mut st, "tester", Step::Create);
    }
    let edit = RevisionEdit { index: 1, date: "2026-12-21".into(), author: "Ann".into(), description: "Corrected".into() };
    st.editing = Some(edit.clone());
    let notice = one_step(&mut session, &mut st, "tester", Step::Edit(edit));
    assert_eq!(notice, Some(Ok(tr_fmt!("Revision {} changed", "B"))));
    assert!(st.editing.is_none());
    let b = &session.prj.revisions[1];
    assert_eq!((b.date.as_str(), b.author.as_str(), b.description.as_str()), ("2026-12-21", "Ann", "Corrected"));
    st.deleting = Some(1);
    let notice = one_step(&mut session, &mut st, "tester", Step::Delete(1));
    assert_eq!(notice, Some(Ok(tr_fmt!("Revision {} deleted", "B"))));
    assert_eq!(session.prj.revisions.len(), 1);
    assert_eq!(session.prj.info.revision, "A");
    assert!(st.deleting.is_none());
}

/// #1362: the look of the revision markers is one undo step once the gesture ends.
#[test]
fn the_marker_look_is_one_undo_step() {
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let before = project(&session);
    open_marker_look(&mut session, MarkerLook { size: 5.0, ..MarkerLook::default() });
    open_marker_look(&mut session, MarkerLook { size: 6.0, color: Some([0, 0, 255]), ..MarkerLook::default() });
    session.commit(true);
    assert_eq!(session.prj.revision_marking.marker, MarkerLook { size: 6.0, color: Some([0, 0, 255]), ..MarkerLook::default() });
    session.undo();
    assert_eq!(project(&session), before);
}

/// Roadmap F19.3: the watermark and completing a page are one undo step each, the form is empty afterwards.
#[test]
fn draft_pages_are_completed_in_one_step() {
    let mut prj = openecraft_core::sample::demo_project();
    revision::create(&mut prj, "A", "", "", "", false);
    prj.pages[1].description.push('!');
    let id = prj.pages[1].id;
    let mut s = Session::new(prj, None);
    let mut st = RevisionsUi::default();
    assert!(one_step(&mut s, &mut st, "Ann", Step::Drafts(true)).is_none());
    assert!(s.prj.revision_marking.drafts);
    assert!(revisions_step(&mut s, &mut st, "Ann", Step::CompletePages(vec![id])).unwrap().is_err(), "without a reason");
    st.page_reason = "Request 7".into();
    let message = one_step(&mut s, &mut st, "Ann", Step::CompletePages(vec![id])).unwrap().unwrap();
    assert_eq!(message, tr_fmt!("Pages completed for revision {}: {}", "B", 1));
    let data = &s.prj.pages[1].revision_data[0];
    assert_eq!((data.user.as_str(), data.reason.as_str()), ("Ann", "Request 7"));
    assert!(!data.date.is_empty() && st.page_reason.is_empty());
}

/// Roadmap F19.3: the reason for deleted pages and the merge of revisions are one undo step each.
#[test]
fn deleted_pages_are_explained_and_revisions_merged_in_one_step_each() {
    let mut prj = openecraft_core::sample::demo_project();
    revision::create(&mut prj, "A", "", "", "", false);
    let id = prj.pages.last().unwrap().id;
    prj.pages.pop();
    let mut s = Session::new(prj, None);
    let mut st = RevisionsUi { deleted_reason: "Not needed".into(), ..Default::default() };
    one_step(&mut s, &mut st, "Ann", Step::ExplainDeleted(vec![id])).unwrap().unwrap();
    assert_eq!((s.prj.revision_marking.deleted[0].reason.as_str(), s.prj.revision_marking.deleted[0].user.as_str(), st.deleted_reason.as_str()), ("Not needed", "Ann", ""));
    st.name = "B".into();
    one_step(&mut s, &mut st, "Ann", Step::Create);
    (st.merge_from, st.merge_to) = ("A".into(), "B".into());
    let message = one_step(&mut s, &mut st, "Ann", Step::Merge).unwrap().unwrap();
    assert_eq!(message, tr_fmt!("Revisions merged into {}", "B"));
    assert!(s.prj.revisions.len() == 1 && st.merge_from.is_empty());
}

/// The texts drawn in `shape`.
fn texts(shape: &egui::Shape, out: &mut Vec<String>) {
    match shape {
        egui::Shape::Text(t) => out.push(t.galley.text().to_string()),
        egui::Shape::Vec(v) => v.iter().for_each(|s| texts(s, out)),
        _ => {}
    }
}

/// Off since before the last release and by a person: it is in the pane all the same, without being recorded.
#[test]
fn the_pane_always_shows_a_safety_check_that_is_off() {
    let mut prj = openecraft_core::sample::demo_project();
    prj.workflow = Default::default();
    prj.check_settings.set_enabled("safety", false);
    revision::create(&mut prj, "Z", "", "", "", false);
    let mut session = Session::new(prj, None);
    session.refresh_analysis(&openecraft_api::Plugins::new(Vec::<String>::new()));
    let (mut st, mut marks, ctx, mut shown) = (RevisionsUi::default(), false, egui::Context::default(), Vec::new());
    for _ in 0..2 {
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900., 900.))), ..Default::default() };
        let mut full = ctx.run_ui(input, |ui| _ = revisions_pane(&mut session, &mut st, "tester", &mut marks, ui));
        full.shapes.iter().for_each(|c| texts(&c.shape, &mut shown));
        full.textures_delta.clear();
    }
    assert!(shown.iter().any(|t| t.contains("safety check safety is switched off")), "{shown:?}");
    assert!(session.prj.check_settings.agent_changes.is_empty());
}

/// Which check is off is seen at once; the number comes from a job, one at a time, and never from an earlier state.
#[test]
fn the_findings_of_a_weakened_check_are_counted_beside_the_window() {
    use std::sync::{Arc, Mutex};
    let queue: Arc<Mutex<Vec<openecraft_jobs::Work>>> = Default::default();
    let q = queue.clone();
    let mut prj = openecraft_core::sample::demo_project();
    prj.electrical.safety = vec![openecraft_core::model::safety::SafetyFunction { name: "Stop".into(), ..Default::default() }];
    prj.check_settings.set_enabled("safety", false);
    let mut session = Session::new(prj, None);
    let mut weak = WeakChecks::default();
    weak.runner = Some(openecraft_jobs::Runner::new(move |w| q.lock().unwrap().push(w), || {}));
    let found = |weak: &mut WeakChecks, session: &Session| weak.of(session).iter().map(|w| (w.check, w.findings)).collect::<Vec<_>>();
    let run = || queue.lock().unwrap().drain(..).collect::<Vec<_>>().into_iter().map(|w| w()).count();
    assert_eq!(found(&mut weak, &session), [("safety", None)]);
    // The project changes while it counts: no second job beside the first, whose number is not taken.
    session.prj.test_edit().electrical.safety.push(openecraft_core::model::safety::SafetyFunction { name: "Door".into(), ..Default::default() });
    session.commit(true);
    assert_eq!(found(&mut weak, &session), [("safety", None)]);
    assert_eq!(run(), 1);
    assert_eq!(found(&mut weak, &session), [("safety", None)]);
    assert_eq!(run(), 1);
    assert_eq!(found(&mut weak, &session), [("safety", Some(2))]);
    assert_eq!(run(), 0, "counted once");
    // Another project at the same revision of its history is another state.
    let other = Session::new(openecraft_core::sample::demo_project(), None);
    assert!(found(&mut weak, &other).is_empty());
}

/// A project whose only check scheme is a standard's: the pane asks again when that one changes, General having none.
#[test]
fn a_scheme_of_a_standard_changed_outside_is_named_in_the_pane() {
    use openecraft_core::fsys::{Fs, MemoryFs};
    use openecraft_core::store::{ProjectFolderStore, ProjectStore};
    let fs: Fs = MemoryFs::shared();
    let manifest = std::path::PathBuf::from("/projects/plant/plant.oecproj");
    ProjectFolderStore::create_in(&fs, &manifest, &openecraft_core::sample::demo_project()).unwrap();
    let open = || {
        let loaded = ProjectFolderStore::open_in(&fs, &manifest).unwrap().load().unwrap();
        let mut s = Session::new(Project::default(), None);
        s.replace_in(Some(fs.clone()), loaded.project, Some(manifest.display().to_string()), None);
        s
    };
    let mut s = open();
    let mut outside = Outside::default();
    assert!(outside.of(&s).is_empty());
    let scheme = |on: bool| serde_json::json!({ "name": "House", "checks": { "safety": { "enabled": on } } });
    s.prj.test_edit().standards.order = vec!["acme".into()];
    s.prj.test_edit().standards.libraries.entry("acme".into()).or_default().put("check_scheme", "House", Some(scheme(true))).unwrap();
    s.commit(true);
    s.fold_now();
    assert!(s.prj.check_settings.schemes.is_empty() && outside.of(&s).is_empty());
    let mut stack = vec![manifest.parent().unwrap().join("library/acme/check_scheme")];
    while let Some(at) = stack.pop() {
        for e in fs.list(&at).unwrap() {
            if e.stat.is_dir {
                stack.push(e.path);
            } else {
                let mut file: serde_json::Value = serde_json::from_slice(&fs.read(&e.path).unwrap()).unwrap();
                file["item"]["checks"]["safety"]["enabled"] = false.into();
                fs.write(&e.path, &serde_json::to_vec_pretty(&file).unwrap()).unwrap();
            }
        }
    }
    drop(s);
    assert_eq!(outside.of(&open()), ["House"], "the same pane, which knew the scheme as it was");
}
