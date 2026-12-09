use super::*;
// uses of the module
use crate::dock::Pane;
use crate::editor::Tool;
use openecraft_core::geom::p;

/// The editor with the demo project open.
fn app() -> (App, egui::Context) {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.session = crate::session::Session::new(openecraft_core::sample::demo_project(), None);
    app.closed = false;
    (app, ctx)
}

#[test]
fn the_coordinate_window_waits_only_while_the_page_is_worked_in() {
    let (mut app, ctx) = app();
    app.active_doc = Pane::Page;
    app.set_tool(Tool::Line);
    assert!(app.cmd_enabled(Cmd::EnterCoordinates));
    app.run(&ctx, Cmd::EnterCoordinates);
    assert!(app.editor.coords.entry.is_some() && app.editor.coords.entry_focus);
    // Another document: no point can be typed for the page, and none stays queued.
    app.active_doc = Pane::LayoutView;
    assert!(!app.cmd_enabled(Cmd::EnterCoordinates));
    app.editor.typed = Some(p(10.0, 20.0));
    app.editor.coords.finish = true;
    app.coordinate_window(&ctx);
    assert!(app.editor.coords.entry.is_none(), "the window closed");
    assert_eq!((app.editor.typed, app.editor.coords.finish), (None, false));
}

#[test]
fn a_text_that_is_no_point_keeps_the_field_and_its_keys() {
    let (mut app, ctx) = app();
    app.active_doc = Pane::Page;
    app.set_tool(Tool::Line);
    let mut text = "@10 x".to_string();
    app.apply_entry(&ctx, &mut text);
    assert_eq!((text.as_str(), app.editor.typed), ("@10 x", None));
    assert!(app.editor.coords.entry_focus, "the field takes the keys again");
    app.editor.coords.entry_focus = false;
    let mut text = "!10 20".to_string();
    app.apply_entry(&ctx, &mut text);
    assert_eq!((text.as_str(), app.editor.typed), ("", Some(p(10.0, 20.0))));
    assert!(app.editor.coords.entry_focus);
}

#[test]
fn set_base_point_shows_as_on_while_it_waits_for_the_point() {
    let (mut app, ctx) = app();
    app.active_doc = Pane::Page;
    assert_eq!(app.cmd_checked(Cmd::SetBasePoint), Some(false));
    app.run(&ctx, Cmd::SetBasePoint);
    assert_eq!(app.cmd_checked(Cmd::SetBasePoint), Some(true));
    assert!(app.editor.hint().starts_with("Click or type the base point"));
    app.run(&ctx, Cmd::SetBasePoint);
    assert_eq!(app.cmd_checked(Cmd::SetBasePoint), Some(false));
}

#[test]
fn move_by_has_its_own_distance_of_zero() {
    let st = ArrangeUi::default();
    // A reflexive Move must not shift the selection: the copies' distance is separate.
    assert!(!moves(st.move_by));
    assert!(moves(st.copy_by));
    assert!(moves((0.0, -4.0)) && moves((8.0, 0.0)));
}
