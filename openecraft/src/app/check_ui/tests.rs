use super::*;
use crate::session::Session;
use openecraft_api::Plugins;
use openecraft_core::model::checks::Accepted;
use openecraft_core::model::Project;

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

fn issue() -> Issue {
    let mut issue = Issue::plain(Severity::Warning, "A device without a part", None);
    issue.check = "devices".into();
    issue
}

fn step(session: &mut Session, step: Step) -> Result<(), String> {
    check_step(session, &plugins(), step)
}

fn accept(on: bool) -> Step {
    Step::Accept { issue: issue(), on, note: String::new(), user: "nils".into(), date: "2026-12-07".into() }
}

#[test]
fn drawing_the_pane_and_the_settings_writes_nothing() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    let mut prj = openecraft_core::sample::demo_project();
    prj.check_settings.disabled.push("devices".into());
    prj.check_settings.levels.insert("wires.3f9a1c".into(), Level::Off);
    prj.check_settings.accepted.push(Accepted { id: issue().finding_key(), message: "A device".into(), note: "spare".into(), user: "nils".into(), date: "2026-12-07".into(), keyed: false, content: String::new() });
    app.replace_project(prj, None);
    let (before, rev) = (project(&app.session), app.session.history.rev);
    for _ in 0..2 {
        ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200., 900.))), ..Default::default() }, |ui| {
            app.check_tab(ui);
            app.check_settings_body(ui);
        })
        .drop_without_applying_deltas();
        app.session.commit(true);
    }
    assert_eq!(app.session.history.rev, rev);
    assert_eq!(project(&app.session), before);
}

#[test]
fn every_click_is_one_step() {
    let mut session = session();
    let code = issue().code();
    let clicks = vec![
        accept(true),
        Step::Level(code.clone(), Some(Level::Off)),
        Step::Level(code.clone(), Some(Level::Info)),
        Step::Level(code.clone(), None),
        Step::Check("devices".into(), false),
        Step::Check("devices".into(), true),
        Step::Check("wires".into(), false),
        Step::Unaccept(issue().finding_key()),
        accept(true),
        accept(false),
    ];
    for click in clicks {
        one_step(&mut session, |s| step(s, click)).unwrap();
    }
    let s = &session.prj.check_settings;
    assert_eq!(s.disabled_checks(), ["wires"]);
    assert!(s.message_levels().is_empty() && s.accepted.is_empty());
}

#[test]
fn accepting_keeps_who_when_and_what() {
    let mut session = session();
    step(&mut session, accept(true)).unwrap();
    let a = &session.prj.check_settings.accepted[0];
    assert_eq!((a.id.as_str(), a.message.as_str(), a.user.as_str(), a.date.as_str()), (issue().finding_key().as_str(), "A device without a part", "nils", "2026-12-07"));
}

#[test]
fn typing_a_note_is_one_step_when_it_ends() {
    let mut session = session();
    step(&mut session, accept(true)).unwrap();
    let (before, rev) = (project(&session), session.history.rev);
    for text in ["s", "sp", "spare"] {
        let mut s = session.prj.check_settings.clone();
        s.accepted[0].note = text.into();
        open_check_settings(&mut session, s).unwrap();
    }
    assert_eq!(session.history.rev, rev, "nothing committed while typing");
    assert!(session.commit(true));
    assert_eq!(session.history.rev, rev + 1);
    assert_eq!(session.prj.check_settings.accepted[0].note, "spare");
    session.undo();
    assert_eq!(project(&session), before);
    // Unchanged settings open nothing.
    let same = session.prj.check_settings.clone();
    open_check_settings(&mut session, same).unwrap();
    assert!(!session.has_open_ops());
}

#[test]
fn a_click_commits_the_typing_before_it_as_a_step_of_its_own() {
    let mut session = session();
    step(&mut session, accept(true)).unwrap();
    let mut s = session.prj.check_settings.clone();
    s.accepted[0].note = "spare".into();
    open_check_settings(&mut session, s).unwrap();
    let rev = session.history.rev;
    step(&mut session, Step::Check("wires".into(), false)).unwrap();
    assert_eq!(session.history.rev, rev + 2);
    session.undo();
    assert_eq!(session.prj.check_settings.accepted[0].note, "spare");
    assert!(session.prj.check_settings.disabled_checks().is_empty());
}

#[test]
fn the_messages_no_longer_reported_are_taken_back_in_one_step() {
    let mut session = session();
    let mut other = issue();
    other.check = "wires".into();
    step(&mut session, accept(true)).unwrap();
    step(&mut session, Step::Accept { issue: other.clone(), on: true, note: String::new(), user: String::new(), date: String::new() }).unwrap();
    one_step(&mut session, |s| step(s, Step::RemoveStale(vec![issue().finding_key()]))).unwrap();
    let ids: Vec<&str> = session.prj.check_settings.accepted.iter().map(|a| a.id.as_str()).collect();
    assert_eq!(ids, [other.finding_key()]);
}

#[test]
fn the_commands_with_the_check_settings_plugin_switched_off_are_refused_and_change_nothing() {
    let mut plugins = plugins();
    plugins.set_enabled("check_settings", false);
    assert!(plugins.command("set_check").is_none());
    let mut session = session();
    let (before, rev) = (project(&session), session.history.rev);
    let clicks = [accept(true), Step::Level("devices".into(), Some(Level::Off)), Step::Level("devices".into(), None), Step::Check("devices".into(), false)];
    for click in clicks {
        assert_eq!(check_step(&mut session, &plugins, click), Err(plugin_off().to_string()));
    }
    assert_eq!(project(&session), before);
    assert_eq!(session.history.rev, rev);
}

#[test]
fn importing_a_check_scheme_is_one_step_and_a_bad_file_changes_nothing() {
    let mut session = session();
    let scheme = r#"{ "disabled": ["wires"], "levels": { "devices.3f9a1c": "Off" } }"#;
    one_step(&mut session, |s| step(s, Step::ApplyScheme(scheme.into()))).unwrap();
    assert_eq!(session.prj.check_settings.disabled_checks(), ["wires"]);
    assert_eq!(session.prj.check_settings.level("devices.3f9a1c"), Some(Level::Off));
    let (before, rev) = (project(&session), session.history.rev);
    assert!(step(&mut session, Step::ApplyScheme("[1]".into())).is_err());
    assert_eq!(project(&session), before);
    assert_eq!(session.history.rev, rev);
}

#[test]
fn entries_a_scheme_holds_with_codes_the_commands_refuse_are_removed_by_their_stored_key() {
    let mut session = session();
    let scheme = r#"{ "levels": { "Wires.3F9A1C": "Off", " wires.3f9a1c": "Info", "my-check": "Off" } }"#;
    step(&mut session, Step::ApplyScheme(scheme.into())).unwrap();
    let mut settings = session.prj.check_settings.clone();
    settings.accepted.push(Accepted { id: " odd id".into(), ..Default::default() });
    open_check_settings(&mut session, settings).unwrap();
    session.commit(true);
    for code in ["Wires.3F9A1C", " wires.3f9a1c", "my-check"] {
        one_step(&mut session, |s| step(s, Step::RemoveLevel(code.into()))).unwrap();
    }
    assert!(session.prj.check_settings.message_levels().is_empty());
    one_step(&mut session, |s| step(s, Step::Unaccept(" odd id".into()))).unwrap();
    assert!(session.prj.check_settings.accepted.is_empty());
}

/// The demo with the check schemes `strict` (the devices in the category Devices, the cables off) and `loose`.
fn with_schemes() -> Session {
    use openecraft_core::model::checks::CheckScheme;
    let mut prj = openecraft_core::sample::demo_project();
    let mut strict = CheckScheme { name: "strict".into(), ..Default::default() };
    strict.change("devices", |e| e.category = "Devices".into());
    strict.change("cables", |e| e.enabled = false);
    prj.check_settings.schemes = vec![strict, CheckScheme { name: "loose".into(), ..Default::default() }];
    Session::new(prj, None)
}

#[test]
fn choosing_a_check_scheme_in_the_pane_is_one_step_that_undoes() {
    let mut session = with_schemes();
    assert_eq!(schemes(&session.prj.check_settings), (vec!["strict".to_string(), "loose".to_string()], String::new()));
    one_step(&mut session, |s| step(s, Step::UseScheme("strict".into()))).unwrap();
    assert_eq!(schemes(&session.prj.check_settings).1, "strict");
    assert!(!session.prj.check_settings.is_enabled("cables"));
    one_step(&mut session, |s| step(s, Step::UseScheme(String::new()))).unwrap();
    assert!(session.prj.check_settings.is_enabled("cables"));
    assert!(step(&mut session, Step::UseScheme("missing".into())).is_err());
    let mut off = plugins();
    off.set_enabled("check_settings", false);
    let before = project(&session);
    assert_eq!(check_step(&mut session, &off, Step::UseScheme("loose".into())), Err(plugin_off().to_string()));
    assert_eq!(project(&session), before);
}

#[test]
fn the_messages_are_grouped_by_the_category_of_their_check() {
    let mut session = with_schemes();
    let found = |check: &str, n: usize| {
        let mut i = Issue::plain(Severity::Warning, format!("{check} {n}"), None);
        i.check = check.into();
        i
    };
    let rows = vec![found("wires", 1), found("devices", 1), found("wires", 2), found("devices", 2)];
    // Without a scheme in use: one group without a heading.
    let groups = by_category(&session.prj.check_settings, rows.clone(), |i| i.check.as_str());
    assert_eq!(groups.len(), 1);
    assert_eq!((groups[0].0.as_str(), groups[0].1.len()), ("", 4));
    step(&mut session, Step::UseScheme("strict".into())).unwrap();
    let groups = by_category(&session.prj.check_settings, rows, |i| i.check.as_str());
    let shown: Vec<(&str, Vec<String>)> = groups.iter().map(|(c, list)| (c.as_str(), list.iter().map(Issue::message).collect())).collect();
    assert_eq!(shown, [("Devices", vec!["devices 1".to_string(), "devices 2".into()]), ("", vec!["wires 1".to_string(), "wires 2".into()])]);
}

/// #1150: the hover of a message tells who accepted it when and why, and for one that came back what it said.
#[test]
fn the_hover_tells_the_acceptance_of_a_message() {
    let mut settings = openecraft_core::model::checks::CheckSettings::default();
    let mut found = issue();
    assert_eq!(acceptance_text(&settings, &found), None);
    settings.accepted.push(Accepted { id: found.finding_key(), message: "A device without a part (before)".into(), note: "spare".into(), user: "nils".into(), date: "2026-12-07".into(), ..Default::default() });
    found.accepted = true;
    assert_eq!(acceptance_text(&settings, &found).unwrap(), "Accepted as checked by nils on 2026-12-07: spare");
    found.accepted = false;
    assert!(acceptance_text(&settings, &found).unwrap().ends_with("it said: A device without a part (before)"));
}

#[test]
fn the_quick_fix_of_a_message_runs_its_command_as_one_step() {
    let mut prj = openecraft_core::sample::demo_project();
    // A contact of the demo drawn once more, without wires, on another page.
    let idx = openecraft_core::index::Index::build(&prj);
    let at = idx.devices.values().flat_map(|d| &d.auxs).next().unwrap().clone();
    let contact = prj.pages[at.page].symbols.iter().find(|s| s.id == at.sym_id).unwrap().clone();
    let other = prj.pages.iter().position(|p| p.kind == openecraft_core::model::PageKind::Schematic && prj.analysed(p) && !p.symbols.iter().any(|s| s.tag == contact.tag)).unwrap();
    let second = openecraft_core::model::SymbolInst { id: prj.new_id(), pos: openecraft_core::geom::p(380.0, 60.0), ..contact.clone() };
    prj.pages[other].symbols.push(second.clone());
    let mut session = Session::new(prj, None);
    one_step(&mut session, |s| step(s, Step::Fix("link_placement".into(), serde_json::json!({ "id": second.id, "function": contact.id }))).unwrap());
    assert_eq!(session.prj.function_id(second.id), Ok(contact.id));
    assert!(step(&mut session, Step::Fix("no_such_command".into(), serde_json::json!({}))).is_err());
}
