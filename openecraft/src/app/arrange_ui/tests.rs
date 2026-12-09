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

/// A frame of `f` with the keys `keys` pressed.
fn frame(ctx: &egui::Context, keys: &[egui::Key], f: impl FnMut(&mut egui::Ui)) {
    let events = keys.iter().map(|&key| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE }).collect();
    let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200., 800.))), events, ..Default::default() };
    ctx.run_ui(input, f).drop_without_applying_deltas();
}

/// A frame of the coordinate window as the app draws it, with Esc given to the dialogs.
fn window_frame(app: &mut App, ctx: &egui::Context, keys: &[egui::Key]) {
    frame(ctx, keys, |ui| {
        app.dialogs.begin(ui.input(|i| i.key_pressed(egui::Key::Escape)), &[]);
        app.arrange_windows(ui.ctx());
    });
}

#[test]
fn esc_in_the_coordinate_window_cancels_the_shape_then_closes_it() {
    let (mut app, ctx) = app();
    app.active_doc = Pane::Page;
    app.set_tool(Tool::Polyline);
    app.run(&ctx, Cmd::EnterCoordinates);
    window_frame(&mut app, &ctx, &[]);
    // A started polyline (the editor keeps it): the first Esc drops it, the window stays.
    let mut prj = openecraft_core::model::Project::default();
    page_frame(&mut app, &ctx, &mut prj, |_, _| {});
    app.editor.typed = Some(p(40.0, 40.0));
    page_frame(&mut app, &ctx, &mut prj, |_, _| {});
    page_frame(&mut app, &ctx, &mut prj, |_, _| {});
    assert!(app.editor.busy());
    window_frame(&mut app, &ctx, &[egui::Key::Escape]);
    assert!(!app.editor.busy() && app.editor.coords.entry.is_some(), "the shape went, the window stays");
    window_frame(&mut app, &ctx, &[egui::Key::Escape]);
    assert!(app.editor.coords.entry.is_none(), "nothing left to cancel: the window closes");
    assert_eq!(app.editor.tool, Tool::Polyline);
}

/// A frame of `before` (the status bar) and then of the page editor on `prj`, as the app
/// draws them.
fn page_frame(app: &mut App, ctx: &egui::Context, prj: &mut openecraft_core::model::Project, mut before: impl FnMut(&mut App, &mut egui::Ui)) {
    let idx = openecraft_core::index::Index::build(prj);
    let an = openecraft_core::analysis::Analysis::build(prj);
    frame(ctx, &[], |ui| {
        before(app, ui);
        app.editor.ui(ui, prj, 0, &idx, &an);
    });
}

#[test]
fn enter_in_the_status_bar_field_reaches_only_the_field() {
    let (mut app, ctx) = app();
    app.active_doc = Pane::Page;
    app.set_tool(Tool::Wire);
    let mut prj = openecraft_core::model::Project::default();
    page_frame(&mut app, &ctx, &mut prj, |_, _| {});
    app.editor.typed = Some(p(40.0, 40.0));
    page_frame(&mut app, &ctx, &mut prj, |_, _| {});
    assert!(app.editor.busy(), "the wire is started");
    // The field takes the keys, then Enter with a point typed in it.
    page_frame(&mut app, &ctx, &mut prj, |app, ui| {
        let r = app.coordinate_field(ui);
        r.request_focus();
    });
    app.arrange_ui.coord = "@20 0".into();
    let idx = openecraft_core::index::Index::build(&prj);
    let an = openecraft_core::analysis::Analysis::build(&prj);
    frame(&ctx, &[egui::Key::Enter], |ui| {
        app.coordinate_field(ui);
        app.editor.ui(ui, &mut prj, 0, &idx, &an);
    });
    assert_eq!(prj.pages[0].wires.len(), 1, "the typed point continued the wire");
    assert!(app.editor.busy() && app.arrange_ui.coord.is_empty());
}

#[test]
fn picking_the_base_point_needs_the_page_and_ends_without_it() {
    let (mut app, ctx) = app();
    app.active_doc = Pane::LayoutView;
    assert!(!app.cmd_enabled(Cmd::SetBasePoint), "no page is worked in");
    app.active_doc = Pane::Page;
    app.run(&ctx, Cmd::SetBasePoint);
    assert!(app.editor.coords.picking_base);
    // Another document: the next click on a page later belongs to its tool.
    app.active_doc = Pane::LayoutView;
    window_frame(&mut app, &ctx, &[]);
    assert!(!app.editor.coords.picking_base);
    // Reset base point and another tool end it too.
    app.active_doc = Pane::Page;
    let page = app.session.prj.pages[app.session.page].id;
    app.editor.coords.set_base(page, p(10.0, 10.0));
    app.run(&ctx, Cmd::SetBasePoint);
    app.run(&ctx, Cmd::ResetBasePoint);
    assert_eq!((app.editor.coords.picking_base, app.editor.coords.base), (false, None));
    app.run(&ctx, Cmd::SetBasePoint);
    app.set_tool(Tool::Line);
    assert!(!app.editor.coords.picking_base);
}

#[test]
fn coordinates_are_not_entered_for_a_page_in_a_window_of_its_own() {
    let (mut app, ctx) = app();
    app.own_windows = true;
    app.active_doc = Pane::Page;
    app.set_tool(Tool::Line);
    assert!(app.cmd_enabled(Cmd::EnterCoordinates));
    app.run(&ctx, Cmd::PageInWindow);
    assert!(app.shell.windows.find(Pane::Page).is_some());
    assert!(!app.cmd_enabled(Cmd::EnterCoordinates), "the keys would not reach the window");
    assert!(app.cmd_enabled(Cmd::SetBasePoint), "clicks reach the page there");
}

#[test]
fn move_by_has_its_own_distance_of_zero() {
    let st = ArrangeUi::default();
    // A reflexive Move must not shift the selection: the copies' distance is separate.
    assert!(!moves(st.move_by));
    assert!(moves(st.copy_by));
    assert!(moves((0.0, -4.0)) && moves((8.0, 0.0)));
}
