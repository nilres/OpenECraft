use super::*;
// uses of the module
use openecraft_panes::app::settings_ui::Section;
use crate::gestures::MouseAction;
use egui::{Context, Pos2, RawInput, Rect};
use openecraft_i18n::Lang;

/// Width of the settings dialog showing `section` of the keys and gestures, after a few
/// frames in `lang`, with `recording` going on.
fn dialog_width(section: Section, lang: Lang, recording: Option<(MouseAction, bool)>) -> f32 {
    openecraft_i18n::with_lang(lang, || {
        let ctx = Context::default();
        let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
        app.settings.open_at(Node::Shortcuts);
        app.settings.section = section;
        app.settings.recording = recording;
        for n in 0..4 {
            let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1280.0, 900.0))), time: Some(f64::from(n) * 0.1), ..Default::default() };
            ctx.run_ui(input, |ui| app.settings_window(ui.ctx())).drop_without_applying_deltas();
        }
        ctx.memory(|m| m.layer_ids().filter(|l| l.order == egui::Order::Middle).filter_map(|l| m.area_rect(l.id)).map(|r| r.width()).fold(0.0, f32::max))
    })
}

#[test]
fn every_section_of_the_keys_and_gestures_fits_the_dialog() {
    for lang in [Lang::En, Lang::De, Lang::Fr] {
        let keys = dialog_width(Section::Keys, lang, None);
        assert!(keys > 500.0, "{lang:?}: {keys}");
        for (section, recording) in [
            (Section::Modifiers, None),
            (Section::Mouse, None),
            (Section::Mouse, Some((MouseAction::Pan3d, true))),
            (Section::WheelTouch, None),
        ] {
            let w = dialog_width(section, lang, recording);
            assert!(w <= keys + 1.0, "{lang:?} {section:?}: the dialog grows from {keys} to {w}");
        }
    }
}

#[test]
fn the_project_settings_wait_for_a_project() {
    for n in Node::PROJECT {
        assert_eq!(n.shown(true), n);
        assert_eq!(n.shown(false), Node::Appearance, "{n:?} is greyed out without a project");
    }
    for n in Node::USER {
        assert_eq!(n.shown(false), n, "{n:?} needs no project");
    }
    // Opened at a project page while no project is open: the appearance is shown.
    let ctx = Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.closed = true;
    app.settings.open_at(Node::WireNumbering);
    ctx.run_ui(RawInput::default(), |ui| app.settings_window(ui.ctx())).drop_without_applying_deltas();
    assert_eq!(app.settings.node, Node::Appearance);
}

thread_local! {
    /// What the settings dialog wrote to the user's file in a test.
    static WRITTEN: std::cell::RefCell<Vec<(String, String)>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn record_setting(key: &str, value: &str) -> Result<(), String> {
    WRITTEN.with(|w| w.borrow_mut().push((key.to_string(), value.to_string())));
    Ok(())
}

fn user_levels(pairs: &[(&str, &str)]) -> openecraft_core::settings::Levels {
    openecraft_core::settings::Levels { user: pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(), ..Default::default() }
}

#[test]
fn the_general_settings_of_the_user_change_the_editor() {
    use openecraft_core::settings::{with_levels, IDENTITY, RECENT_PROJECTS, UNDO_STEPS};
    let ctx = Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.remote.user = "account".into();
    assert_eq!(app.user_name(), "account");
    assert_eq!(app.new_project().info.creator, "");
    with_levels(user_levels(&[(IDENTITY, "J. Doe"), (UNDO_STEPS, "2"), (RECENT_PROJECTS, "3")]), || {
        assert_eq!(app.user_name(), "J. Doe");
        assert_eq!(app.new_project().info.creator, "J. Doe");
        for n in 0..5 {
            app.remember_recent(&format!("p{n}.oec"));
        }
        let paths: Vec<&str> = app.recent.iter().map(|r| r.path.as_str()).collect();
        assert_eq!(paths, ["p4.oec", "p3.oec", "p2.oec"]);
        app.user_settings_changed();
        assert_eq!(app.session.history.limit(), 2);
        app.settings.open_at(Node::General);
        ctx.run_ui(RawInput::default(), |ui| app.settings_window(ui.ctx())).drop_without_applying_deltas();
        assert_eq!(app.settings.node, Node::General);
    });
}

#[test]
fn a_signed_in_project_server_user_signs_whatever_the_identity() {
    use openecraft_core::settings::{with_levels, IDENTITY};
    let ctx = Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.remote.user = "bob".into();
    app.remote.sign_in.signed_in = true;
    with_levels(user_levels(&[(IDENTITY, "Alice")]), || assert_eq!(app.user_name(), "bob"));
    app.remote.sign_in.signed_in = false;
    app.remote.identity = Some("bob@example.com".into());
    with_levels(user_levels(&[(IDENTITY, "Alice")]), || assert_eq!(app.user_name(), "bob"));
}

#[test]
fn projects_of_a_new_window_get_the_identity_as_creator() {
    use openecraft_core::settings::{with_levels, IDENTITY};
    let ctx = Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    with_levels(user_levels(&[(IDENTITY, "J. Doe")]), || {
        assert_eq!(signed(openecraft_core::model::Project::new_default()).info.creator, "J. Doe");
        app.project_in_new_window(&ctx, false);
        let creators: Vec<_> = app.parked.iter().map(|p| p.session.prj.info.creator.clone()).collect();
        assert!(creators.iter().any(|c| c == "J. Doe"), "{creators:?}");
    });
}

#[test]
fn a_name_typed_on_the_general_page_is_written_when_the_page_is_left_or_the_dialog_closes() {
    let ctx = Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.settings.writer = record_setting;
    app.settings.open_at(Node::General);
    app.settings.identity = Some(" J. Doe ".into());
    app.settings.node = Node::Appearance;
    ctx.run_ui(RawInput::default(), |ui| app.settings_window(ui.ctx())).drop_without_applying_deltas();
    assert_eq!(app.settings.identity, None);
    app.settings.node = Node::General;
    app.settings.identity = Some("Someone".into());
    app.settings.open = false;
    ctx.run_ui(RawInput::default(), |ui| app.settings_window(ui.ctx())).drop_without_applying_deltas();
    let written = WRITTEN.with(|w| w.borrow().clone());
    assert_eq!(written, [("project.identity".to_string(), "J. Doe".to_string()), ("project.identity".to_string(), "Someone".to_string())]);
}

#[test]
fn a_changed_undo_step_count_reaches_every_open_project() {
    use openecraft_core::settings::{with_levels, UNDO_STEPS};
    let ctx = Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.project_in_new_window(&ctx, false);
    assert!(!app.parked.is_empty());
    with_levels(user_levels(&[(UNDO_STEPS, "4")]), || app.user_settings_changed());
    assert_eq!(app.session.history.limit(), 4);
    assert!(app.parked.iter().all(|p| p.session.history.limit() == 4));
}

#[test]
fn origin_text_names_the_level() {
    use openecraft_core::settings::SettingLevel;
    openecraft_i18n::with_lang(Lang::En, || {
        assert_eq!(origin_text(SettingLevel::User), "From: User");
        assert_eq!(origin_text(SettingLevel::Default), "From: Program default");
    });
}

fn project(session: &crate::session::Session) -> openecraft_core::model::Project {
    openecraft_core::model::Project::clone(&session.prj)
}

#[test]
fn drawing_the_project_tools_twice_writes_nothing() {
    for plugin_on in [true, false] {
        let ctx = Context::default();
        let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
        app.plugins.set_enabled("management", plugin_on);
        app.settings.open_at(Node::ProjectTools);
        let (rev, writes, before) = (app.session.history.rev, app.session.prj.writes(), project(&app.session));
        for n in 0..2 {
            let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1280.0, 900.0))), time: Some(f64::from(n) * 0.1), ..Default::default() };
            ctx.run_ui(input, |ui| app.settings_window(ui.ctx())).drop_without_applying_deltas();
        }
        assert_eq!((app.session.history.rev, app.session.prj.writes(), app.session.has_open_ops()), (rev, writes, false), "plugin on: {plugin_on}");
        assert_eq!(project(&app.session), before);
        assert_eq!(accept_properties_on(&app.plugins), plugin_on);
    }
}

#[test]
fn the_choice_for_macro_properties_is_one_step_of_the_command_with_exact_undo_and_redo() {
    use openecraft_core::properties::AcceptProperties;
    let plugins = openecraft_api::Plugins::new(Vec::<String>::new());
    let mut session = crate::session::Session::new(openecraft_core::sample::demo_project(), None);
    for accept in [AcceptProperties::Always, AcceptProperties::Never] {
        let (before, rev) = (project(&session), session.history.rev);
        assert_ne!(session.prj.accept_properties_from_macros, accept);
        set_accept_properties(&mut session, &plugins, accept).unwrap();
        assert_eq!(session.prj.accept_properties_from_macros, accept);
        assert_eq!(session.history.rev, rev + 1, "one undo step");
        assert_eq!(session.history.log().entries().last().unwrap().txn.command, "set_accept_properties_from_macros");
        let after = project(&session);
        session.undo();
        assert_eq!(project(&session), before);
        session.redo();
        assert_eq!(project(&session), after);
    }
}

#[test]
fn the_choice_with_the_management_plugin_switched_off_is_refused_and_changes_nothing() {
    let mut plugins = openecraft_api::Plugins::new(Vec::<String>::new());
    plugins.set_enabled("management", false);
    assert!(!accept_properties_on(&plugins));
    let mut session = crate::session::Session::new(openecraft_core::sample::demo_project(), None);
    let (before, rev, writes) = (project(&session), session.history.rev, session.prj.writes());
    let accept = openecraft_core::properties::AcceptProperties::Never;
    assert_ne!(session.prj.accept_properties_from_macros, accept);
    assert!(set_accept_properties(&mut session, &plugins, accept).is_err());
    assert_eq!((project(&session), session.history.rev, session.prj.writes()), (before, rev, writes));
}
