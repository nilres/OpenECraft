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

#[test]
fn the_general_settings_of_the_user_change_the_editor() {
    use openecraft_core::settings::{with_levels, Levels, IDENTITY, RECENT_PROJECTS, UNDO_STEPS};
    let user = [(IDENTITY, "J. Doe"), (UNDO_STEPS, "2"), (RECENT_PROJECTS, "3")].into_iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    let ctx = Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.remote.user = "account".into();
    assert_eq!(app.user_name(), "account");
    assert_eq!(app.new_project().info.creator, "");
    with_levels(Levels { user, ..Default::default() }, || {
        assert_eq!(app.user_name(), "J. Doe");
        assert_eq!(app.new_project().info.creator, "J. Doe");
        for n in 0..5 {
            app.remember_recent(&format!("p{n}.oec"));
        }
        assert_eq!(app.recent, ["p4.oec", "p3.oec", "p2.oec"]);
        app.user_settings_changed();
        assert_eq!(app.session.history.limit(), 2);
        app.settings.open_at(Node::General);
        ctx.run_ui(RawInput::default(), |ui| app.settings_window(ui.ctx())).drop_without_applying_deltas();
        assert_eq!(app.settings.node, Node::General);
    });
}
