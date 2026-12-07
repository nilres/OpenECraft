use super::*;
use crate::session::Session;
use openecraft_api::Plugins;
use openecraft_core::model::Project;
use serde_json::Value;

fn project(session: &Session) -> Project {
    Project::clone(&session.prj)
}

/// Runs `f`, checks that it wrote one undo step that takes the project back exactly, and redoes it.
fn one_step<R>(session: &mut Session, f: impl FnOnce(&mut Session) -> R) -> R {
    let before = project(session);
    let rev = session.history.rev;
    let r = f(session);
    let after = project(session);
    assert_ne!(after, before, "the step changed the project");
    assert_eq!(session.history.rev, rev + 1, "one undo step");
    session.undo();
    assert_eq!(project(session), before);
    session.redo();
    assert_eq!(project(session), after);
    r
}

fn plugins() -> Plugins {
    Plugins::new(Vec::<String>::new())
}

fn session() -> Session {
    Session::new(openecraft_core::sample::demo_project(), None)
}

fn step(session: &mut Session, step: Step) -> Result<Done, String> {
    integration_step(session, &plugins(), step)
}

fn pdm() -> &'static integration::Connector {
    integration::connector("pdm").unwrap()
}

fn profile(name: &str) -> Profile {
    Profile { name: name.into(), connector: "erp".into(), mapping: Default::default() }
}

/// The exchange file of the PDM connector with a document number the project does not have.
fn changed_file(session: &mut Session) -> String {
    session.analysis_now(&plugins());
    let mut copy = project(session);
    let text = integration::export(&mut copy, &session.analysis, pdm(), "");
    let mut v: Value = serde_json::from_str(&text).unwrap();
    v["project"]["document_number"] = "DOC-100".into();
    v.to_string()
}

#[test]
fn drawing_the_pane_writes_nothing() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    let mut prj = openecraft_core::sample::demo_project();
    prj.integration.profiles.push(profile("SAP"));
    app.replace_project(prj, None);
    let text = changed_file(&mut app.session);
    app.integration_review("pdm", "file.json", text);
    let (before, rev) = (project(&app.session), app.session.history.rev);
    for tab in [Tab::Exchange, Tab::Profiles, Tab::Linked, Tab::Log] {
        app.integration_ui.tab = tab;
        for _ in 0..2 {
            ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200., 900.))), ..Default::default() }, |ui| app.integration_pane(ui)).drop_without_applying_deltas();
            app.session.commit(true);
        }
    }
    assert_eq!(app.session.history.rev, rev);
    assert_eq!(project(&app.session), before);
}

#[test]
fn every_click_is_one_step() {
    let mut session = session();
    one_step(&mut session, |s| step(s, Step::AddProfile(" SAP ".into(), "erp"))).unwrap();
    assert_eq!(session.prj.integration.profiles, [profile("SAP")]);
    one_step(&mut session, |s| step(s, Step::AddProfile("Other".into(), "pdm"))).unwrap();
    one_step(&mut session, |s| step(s, Step::RemoveProfile(0, "SAP".into()))).unwrap();
    assert_eq!(session.prj.integration.profiles.len(), 1);
    let text = one_step(&mut session, |s| step(s, Step::Export(pdm(), "2026-12-07".into()))).unwrap();
    let Done::Text(text) = text else { panic!("the text of the file") };
    assert!(text.contains("documents"));
    assert_eq!(session.prj.integration.log.len(), 1);
    assert!(session.prj.integration.baseline.contains_key("pdm"));
}

#[test]
fn a_profile_is_addressed_by_row_and_name_and_a_stale_click_changes_nothing() {
    let mut session = session();
    step(&mut session, Step::AddProfile("SAP".into(), "erp")).unwrap();
    let (before, rev) = (project(&session), session.history.rev);
    assert!(step(&mut session, Step::RemoveProfile(0, "Other".into())).is_err());
    assert!(step(&mut session, Step::RemoveProfile(3, "SAP".into())).is_err());
    assert!(step(&mut session, Step::AddProfile("SAP".into(), "erp")).is_err(), "no second profile of the name");
    assert!(step(&mut session, Step::AddProfile("  ".into(), "erp")).is_err());
    assert!(open_profile(&mut session, 0, profile("Other")).is_err());
    assert!(open_profile(&mut session, 2, profile("SAP")).is_err());
    assert_eq!(project(&session), before);
    assert_eq!(session.history.rev, rev);
}

#[test]
fn a_profile_with_an_odd_name_of_an_old_file_is_removed_by_its_row() {
    let mut session = session();
    let mut prj = project(&session);
    prj.integration.profiles = vec![profile(" SAP"), profile(" SAP")];
    session = Session::new(prj, None);
    one_step(&mut session, |s| step(s, Step::RemoveProfile(1, " SAP".into()))).unwrap();
    assert_eq!(session.prj.integration.profiles, [profile(" SAP")]);
}

#[test]
fn typing_a_column_name_is_one_step_when_it_ends() {
    let mut session = session();
    step(&mut session, Step::AddProfile("SAP".into(), "erp")).unwrap();
    let (before, rev) = (project(&session), session.history.rev);
    for text in ["M", "MA", "MATNR"] {
        let mut p = profile("SAP");
        p.mapping.insert("erp_number".into(), text.into());
        open_profile(&mut session, 0, p).unwrap();
    }
    assert_eq!(session.history.rev, rev, "nothing committed while typing");
    assert!(session.commit(true));
    assert_eq!(session.history.rev, rev + 1);
    assert_eq!(session.prj.integration.profiles[0].mapping["erp_number"], "MATNR");
    session.undo();
    assert_eq!(project(&session), before);
    session.redo();
    assert_eq!(session.prj.integration.profiles[0].mapping["erp_number"], "MATNR");
    // Unchanged opens nothing.
    let same = session.prj.integration.profiles[0].clone();
    open_profile(&mut session, 0, same).unwrap();
    assert!(!session.has_open_ops());
}

#[test]
fn a_click_commits_the_typing_before_it_as_a_step_of_its_own() {
    let mut session = session();
    step(&mut session, Step::AddProfile("SAP".into(), "erp")).unwrap();
    let mut p = profile("SAP");
    p.mapping.insert("erp_number".into(), "MATNR".into());
    open_profile(&mut session, 0, p).unwrap();
    let rev = session.history.rev;
    step(&mut session, Step::AddProfile("Other".into(), "erp")).unwrap();
    assert_eq!(session.history.rev, rev + 2);
    session.undo();
    assert_eq!(session.prj.integration.profiles.len(), 1);
    assert_eq!(session.prj.integration.profiles[0].mapping["erp_number"], "MATNR");
}

#[test]
fn an_import_is_one_step_and_a_bad_one_changes_nothing() {
    let mut session = session();
    let text = changed_file(&mut session);
    session.analysis_now(&plugins());
    let preview = integration::import(&session.prj, &session.analysis, pdm(), &text, &Default::default()).unwrap();
    assert_eq!(preview.changes.len(), 1, "{:?}", preview.changes);
    let n = one_step(&mut session, |s| step(s, Step::Apply(pdm(), preview.changes.clone(), "2026-12-07".into()))).unwrap();
    assert_eq!(n, Done::Count(1));
    assert_eq!(session.prj.integration.project.number, "DOC-100");
    assert_eq!(session.prj.integration.log.last().map(|e| e.count), Some(1));
    // A file that is no exchange file gives no preview: nothing to take over.
    let (before, rev) = (project(&session), session.history.rev);
    assert!(integration::import(&session.prj, &session.analysis, pdm(), "[1", &Default::default()).is_err());
    assert_eq!(project(&session), before);
    assert_eq!(session.history.rev, rev);
}

#[test]
fn adding_a_profile_with_the_integration_plugin_switched_off_is_refused_and_changes_nothing() {
    let mut plugins = plugins();
    plugins.set_enabled("integration", false);
    assert!(plugins.command("set_integration_profile").is_none());
    let mut session = session();
    let (before, rev) = (project(&session), session.history.rev);
    assert!(integration_step(&mut session, &plugins, Step::AddProfile("SAP".into(), "erp")).is_err());
    assert_eq!(project(&session), before);
    assert_eq!(session.history.rev, rev);
}
