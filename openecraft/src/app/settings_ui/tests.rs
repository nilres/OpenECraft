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
