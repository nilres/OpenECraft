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
    assert_eq!((draft.text.as_str(), draft.project), (LABEL, crate::projects::MAIN));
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
    assert_eq!(draft.target, Target::PropertyDraft(app.properties_ui.draft_gen()));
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

#[test]
fn a_definition_being_edited_in_the_property_database_opens_as_that_draft() {
    let mut app = app();
    app.properties_ui.edit(label(&app).clone());
    app.open_format("user.label");
    assert_eq!(app.format.as_ref().map(|d| d.target.clone()), Some(Target::PropertyDraft(app.properties_ui.draft_gen())));
}

#[test]
fn saving_a_definition_gives_its_draft_in_the_property_database_the_new_text() {
    let mut app = app();
    app.open_format("user.label");
    app.properties_ui.edit(label(&app).clone());
    let mut draft = app.format.take().unwrap();
    draft.text = edited(&draft.text);
    app.save_format(&draft).unwrap();
    assert_eq!(app.properties_ui.draft_def().unwrap().format.text, draft.text, "saving the draft later keeps the new text");
}

#[test]
fn a_replaced_draft_of_the_property_database_does_not_take_the_text() {
    let mut app = app();
    app.properties_ui.edit(label(&app).clone());
    app.open_format_of_draft();
    let mut draft = app.format.take().unwrap();
    draft.text = edited(&draft.text);
    // The same definition opened again is another draft, with the same text.
    app.properties_ui.edit(label(&app).clone());
    assert!(app.save_format(&draft).is_err());
    assert_eq!(app.properties_ui.draft_def().unwrap().format.text, LABEL);
}

#[test]
fn the_check_follows_the_project_and_the_class_of_the_definition() {
    let mut app = app();
    app.open_format("user.label");
    let mut draft = app.format.take().unwrap();
    draft.text = "user.later".into();
    let def = app.format_def(&draft).unwrap();
    assert!(!draft.checked(&app.session.prj, app.session.history.state(), &def).errors.is_empty());
    app.session.edit(Origin::Editor, "define_property", |prj| properties::define(prj, PropDef { key: "user.later".into(), name: "Later".into(), class: ObjectClass::Device, ..Default::default() })).unwrap();
    assert!(draft.checked(&app.session.prj, app.session.history.state(), &def).errors.is_empty(), "checked again after the edit");
    let page = PropDef { class: ObjectClass::Page, kinds: vec![ObjectClass::Page], ..def };
    assert!(!draft.checked(&app.session.prj, app.session.history.state(), &page).errors.is_empty(), "a page has no property user.later");
}

#[test]
fn a_refused_row_stays_typed_and_blocks_saving_until_an_edit_succeeds() {
    let mut app = app();
    app.open_format("user.label");
    let mut draft = app.format.take().unwrap();
    draft.editing = Some((List::Items, 0, String::new(), "(".into()));
    apply(&mut draft, RowEdit::Set(List::Items, 0, String::new(), "(".into()));
    assert!(draft.error.is_some() && draft.editing.is_some());
    assert_eq!(draft.text, LABEL);
    let before = app.session.prj.clone();
    assert!(app.save_format(&draft).is_err());
    assert_eq!(app.session.prj, before);
    // The rows move: what was typed for the first one is dropped.
    apply(&mut draft, RowEdit::Move(List::Items, 1, 0));
    assert!(draft.error.is_none() && draft.editing.is_none());
    assert_eq!(Elements::of(&draft.text).unwrap().items()[0].text, "user.code");
}

#[test]
fn a_key_the_format_cannot_write_is_refused() {
    assert!(representable("user.code"));
    assert!(!representable("user.my-key") && !representable("if"));
    let mut app = app();
    app.open_format("user.label");
    let mut draft = app.format.take().unwrap();
    apply(&mut draft, RowEdit::Pick(1, "user.my-key".into()));
    assert!(draft.error.is_some());
    assert_eq!(draft.text, LABEL);
    draft.text.clear();
    apply(&mut draft, RowEdit::AddProperty("user.my-key".into()));
    assert!(draft.text.is_empty());
    apply(&mut draft, RowEdit::AddProperty("user.code".into()));
    assert_eq!(draft.text, "user.code");
}

#[test]
fn a_viewer_cannot_save_a_format() {
    use openecraft_core::collab::{Opened, Session, Shared, Snapshot};
    let mut app = app();
    let opened = Opened { session: Session { user: "anna".into(), session: "s1".into() }, first_id: 100, snapshot: Snapshot::default(), rights: Vec::new() };
    app.remote.shared = Some(Shared::open("plant", opened).0);
    app.remote.role = Some(openecraft_core::collab::ProjectRole::Viewer);
    app.open_format("user.label");
    let mut draft = app.format.take().unwrap();
    draft.text = edited(&draft.text);
    let before = app.session.prj.clone();
    assert!(app.save_format(&draft).is_err());
    assert_eq!(app.session.prj, before);
}

fn frame(app: &mut App, ctx: &egui::Context) {
    ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000., 700.))), ..Default::default() }, |ui| {
        app.dialogs.begin(false, &[]);
        app.format_window(ui.ctx());
    })
    .drop_without_applying_deltas();
}

#[test]
fn the_dialog_works_on_its_own_project_and_closes_with_it() {
    let mut app = app();
    let ctx = egui::Context::default();
    app.open_format("user.label");
    let mut other = Project::new_default();
    other.info.name = "Other".into();
    app.open_project_window(other, None);
    let n = *app.projects.ids().last().unwrap();
    app.activate(n);
    frame(&mut app, &ctx);
    assert_eq!(app.current, n, "the project in front comes back");
    let draft = app.format.as_ref().unwrap();
    assert_eq!(draft.project, crate::projects::MAIN);
    assert!(draft.checked.is_some(), "the definition is found in its own project");
    app.format.as_mut().unwrap().project = n + 1;
    frame(&mut app, &ctx);
    assert!(app.format.is_none(), "a project that is gone closes the dialog");
}
