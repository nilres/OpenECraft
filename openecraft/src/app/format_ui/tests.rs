use super::*;
use openecraft_core::engine::Origin;
use openecraft_core::properties::FormatDef;

const LABEL: &str = "-- the label\n\"K:\" & user.code";

/// The demo project with a property `user.code` and the block property `user.label`.
fn app() -> App {
    let mut app = App::new(&eframe::CreationContext::_new_kittest(egui::Context::default()));
    app.session = crate::session::Session::new(openecraft_core::sample::demo_project(), None);
    app.closed = false;
    app.session.edit(Origin::Editor, "define_property", |prj| {
        properties::define(prj, PropDef { key: "user.code".into(), name: "Code".into(), class: ObjectClass::Device, ..Default::default() }).unwrap();
        let format = FormatDef { text: LABEL.into(), ..Default::default() };
        properties::define(prj, PropDef { key: "user.label".into(), name: "Label".into(), class: ObjectClass::Device, format, ..Default::default() }).unwrap();
    });
    app
}

fn label(app: &App) -> &PropDef {
    properties::def(&app.session.prj, "user.label").unwrap()
}

/// The text of the label with its first part set as in the Elements tab.
fn edited(text: &str) -> String {
    let mut els = Elements::of(text).unwrap();
    els.set(0, "\"Code: \"").unwrap();
    els.text()
}

#[test]
fn saving_a_definition_is_one_undo_step_and_keeps_its_comment() {
    let mut app = app();
    let steps = app.session.history.undo_steps();
    app.open_format("user.label");
    let mut draft = app.format.take().unwrap();
    assert_eq!((draft.text.as_str(), draft.class), (LABEL, ObjectClass::Device));
    draft.text = edited(&draft.text);
    app.save_format(&draft).unwrap();
    assert_eq!(label(&app).format.text, "-- the label\n\"Code: \" & user.code", "the comment and the layout stay");
    assert!(!label(&app).format.bindings.is_empty(), "the new text is bound");
    assert_eq!(app.session.history.undo_steps(), steps + 1);
    app.session.undo();
    assert_eq!(label(&app).format.text, LABEL);
}

#[test]
fn a_format_changed_meanwhile_is_not_saved() {
    let mut app = app();
    app.open_format("user.label");
    let mut draft = app.format.take().unwrap();
    draft.text = edited(&draft.text);
    app.session.edit(Origin::Editor, "define_property", |prj| {
        let mut d = properties::def(prj, "user.label").unwrap().clone();
        d.format = FormatDef { text: "user.code".into(), ..Default::default() };
        properties::define(prj, d).unwrap();
    });
    let (before, steps) = (app.session.prj.clone(), app.session.history.undo_steps());
    assert!(app.save_format(&draft).is_err());
    assert_eq!(app.session.prj, before);
    assert_eq!(app.session.history.undo_steps(), steps);
}

#[test]
fn a_property_draft_gets_the_text_and_the_project_stays() {
    let mut app = app();
    app.properties_ui.edit(label(&app).clone());
    app.open_format_of_draft();
    let mut draft = app.format.take().unwrap();
    assert_eq!(draft.target, Target::PropertyDraft);
    draft.text = edited(&draft.text);
    let (before, steps) = (app.session.prj.clone(), app.session.history.undo_steps());
    app.save_format(&draft).unwrap();
    assert_eq!(app.session.prj, before);
    assert_eq!(app.session.history.undo_steps(), steps);
    let d = app.properties_ui.draft_def().unwrap();
    assert_eq!(d.format.text, draft.text);
    assert!(d.format.bindings.is_empty(), "the bindings of the old text are dropped");
    // The draft changed since: a second save of the old dialog is refused.
    assert!(app.save_format(&Draft { text: LABEL.into(), ..draft }).is_err());
}

#[test]
fn the_command_opens_a_definition_with_a_format() {
    let mut app = app();
    assert!(app.cmd_enabled(crate::commands::Cmd::EditFormat));
    app.open_format_any();
    assert_eq!(app.format.as_ref().map(|d| d.target.clone()), Some(Target::Definition("user.label".into())));
}
