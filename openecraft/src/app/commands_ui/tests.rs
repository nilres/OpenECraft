use super::*;
// uses of the module

#[test]
fn commands_in_settings_keep_the_window_contents_open() {
    let ctx = egui::Context::default();
    let mut open = true;
    for frame in 0..4 {
        ctx.run_ui(egui::RawInput { time: Some(frame as f64), ..Default::default() }, |ui| {
            let response = egui::Window::new(tr("Settings")).collapsible(false).open(&mut open).show(ui.ctx(), |ui| {
                ui.horizontal(|ui| {
                    ui.label(tr("Updates"));
                    close_command_menu(ui);
                    assert!(!ui.will_parent_close());
                });
            }).unwrap();
            assert!(response.inner.is_some(), "Settings lost its contents in frame {frame}");
        }).textures_delta.clear();
        assert!(open);
    }
}

#[test]
fn commands_in_menus_still_close_the_menu() {
    let ctx = egui::Context::default();
    let mut open = true;
    let mut shown = false;
    ctx.run_ui(egui::RawInput::default(), |ui| {
        let button = ui.button(tr("Help"));
        egui::Popup::menu(&button).open_bool(&mut open).show(|ui| {
            shown = true;
            ui.horizontal(|ui| {
                close_command_menu(ui);
                assert!(ui.will_parent_close());
            });
        });
    }).textures_delta.clear();
    assert!(shown);
    assert!(!open);
}

#[test]
fn home_paste_keeps_the_coordinates_on_another_page_and_in_another_project() {
    use openecraft_core::model::{PageKind, Wire};
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    let blank = || {
        let mut prj = Project::default();
        ops::add_page(&mut prj, PageKind::Schematic, 1);
        prj
    };
    let (a, b) = (openecraft_core::geom::p(100.0, 100.0), openecraft_core::geom::p(100.0, 140.0));
    let mut prj = blank();
    prj.pages[0].wires.push(Wire { id: 500, a, b, ..Default::default() });
    prj.fix_next_id();
    app.replace_project(prj, None);
    app.active_doc = Pane::Page;
    app.session.page = 0;
    app.editor.selection = std::collections::BTreeSet::from([500]);
    app.exec(&ctx, Cmd::Copy);
    let wires = |app: &App, page: usize| app.session.prj.pages[page].wires.iter().map(|w| (w.a, w.b)).collect::<Vec<_>>();
    app.session.page = 1;
    app.exec(&ctx, Cmd::Paste);
    assert_eq!(wires(&app, 1), [(a, b)]);
    // Its first page has the id of the page copied from, but it is another page.
    let other = blank();
    let copied_from = app.session.prj.pages[0].id;
    assert_eq!(other.pages[0].id, copied_from);
    app.replace_project(other, None);
    app.session.page = 0;
    app.exec(&ctx, Cmd::Paste);
    assert_eq!(wires(&app, 0), [(a, b)]);
}

#[test]
fn undo_analyses_the_project_before_the_panes_read_it() {
    use openecraft_core::installation as inst;
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.replace_project(openecraft_core::sample::example("electrical_room").expect("example"), None);
    app.session.refresh(&app.plugins, false);
    while app.session.opening().is_some() {
        app.session.opening_shown();
        app.session.refresh(&app.plugins, false);
    }
    // A socket outlet put into a room and into the schematic of a circuit.
    let breaker = inst::breakers(&app.session.prj, &app.session.analysis.netlist).into_iter().next().expect("breaker").tag;
    let prj = app.session.prj.legacy_mut();
    let ri = prj.layout.enclosures.iter().position(|e| e.is_room()).expect("room");
    let (lo, _) = openecraft_core::panel::bounds(&openecraft_core::panel::outline(&prj.layout.enclosures[ri]));
    let q = openecraft_core::panel::site_poses(prj)[ri].apply([lo[0] + 10.0, 0.0, lo[1] + 1000.0]);
    let id = inst::place_at(prj, ri, "GEN.SOCKET-F-UP", [q[0], q[2]], None).expect("placed");
    inst::into_schematic(prj, &breaker, id, &inst::Options::default()).expect("in the schematic");
    app.session.commit(true);
    app.session.refresh(&app.plugins, false);
    app.run(&ctx, Cmd::Undo);
    let an = &app.session.analysis;
    inst::circuits(&app.session.prj, &an.netlist, &an.connections, None);
    app.run(&ctx, Cmd::Redo);
    let an = &app.session.analysis;
    inst::circuits(&app.session.prj, &an.netlist, &an.connections, None);
}

#[test]
fn undo_from_the_ribbon_leaves_the_device_index_to_the_next_frame() {
    use openecraft_core::installation as inst;
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.replace_project(openecraft_core::sample::example("electrical_room").expect("example"), None);
    app.session.refresh(&app.plugins, false);
    while app.session.opening().is_some() {
        app.session.opening_shown();
        app.session.refresh(&app.plugins, false);
    }
    let devices = |app: &App| app.session.index.devices.keys().cloned().collect::<Vec<String>>();
    let before = devices(&app);
    let breaker = inst::breakers(&app.session.prj, &app.session.analysis.netlist).into_iter().next().expect("breaker").tag;
    let prj = app.session.prj.legacy_mut();
    let ri = prj.layout.enclosures.iter().position(|e| e.is_room()).expect("room");
    let (lo, _) = openecraft_core::panel::bounds(&openecraft_core::panel::outline(&prj.layout.enclosures[ri]));
    let q = openecraft_core::panel::site_poses(prj)[ri].apply([lo[0] + 10.0, 0.0, lo[1] + 1000.0]);
    let id = inst::place_at(prj, ri, "GEN.SOCKET-F-UP", [q[0], q[2]], None).expect("placed");
    inst::into_schematic(prj, &breaker, id, &inst::Options::default()).expect("in the schematic");
    app.session.commit(true);
    app.session.refresh(&app.plugins, false);
    let placed = devices(&app);
    assert_ne!(before, placed);
    // As in `ui`: the index is held while the ribbon runs the command, put back after.
    let frame =|app: &mut App, cmd| {
        let idx = std::mem::take(&mut app.session.index);
        app.run(&ctx, cmd);
        app.session.index = idx;
        app.session.refresh(&app.plugins, false);
    };
    frame(&mut app, Cmd::Undo);
    assert_eq!(devices(&app), before);
    frame(&mut app, Cmd::Redo);
    assert_eq!(devices(&app), placed);
}

/// An app with the demo project whose page editor has a view to go back to.
fn app_with_a_view_left() -> (App, egui::Context) {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.replace_project(openecraft_core::sample::demo_project(), None);
    app.active_doc = Pane::Page;
    app.session.page = 0;
    app.editor.fit_pending = false;
    app.editor.track_view(&app.session.prj, 0, 0.0);
    app.editor.zoom *= 2.0;
    app.editor.track_view(&app.session.prj, 0, 1.0);
    assert!(app.cmd_enabled(Cmd::ViewBack));
    (app, ctx)
}

/// A key pressed while the text field `hello world` has the keyboard with its cursor at
/// `at`: the text and the cursor after it.
fn typed_key(app: &mut App, ctx: &egui::Context, key: egui::Key, modifiers: egui::Modifiers, at: usize) -> (String, usize) {
    use egui::text::{CCursor, CCursorRange, CharIndex};
    use egui::text_edit::TextEditState;
    let id = egui::Id::unique("typed");
    let mut text = String::from("hello world");
    let screen = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0)));
    ctx.run_ui(egui::RawInput { screen_rect: screen, ..Default::default() }, |ui| {
        ui.add(egui::TextEdit::singleline(&mut text).id(id)).request_focus();
    })
    .textures_delta
    .clear();
    let mut state = TextEditState::load(ctx, id).unwrap_or_default();
    state.cursor.set_char_range(Some(CCursorRange::one(CCursor::new(CharIndex(at)))));
    state.store(ctx, id);
    let event = egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers };
    let input = egui::RawInput { screen_rect: screen, events: vec![egui::Event::ModifiersChanged(modifiers), event], ..Default::default() };
    ctx.run_ui(input, |ui| {
        app.command_keys(ui.ctx());
        ui.add(egui::TextEdit::singleline(&mut text).id(id));
    })
    .textures_delta
    .clear();
    let cursor = TextEditState::load(ctx, id).and_then(|s| s.cursor.char_range()).expect("cursor");
    (text, cursor.primary.index.0)
}

#[test]
fn view_back_leaves_alt_left_to_a_text_field_with_the_keyboard() {
    let (mut app, ctx) = app_with_a_view_left();
    let zoom = app.editor.zoom;
    let (_, cursor) = typed_key(&mut app, &ctx, egui::Key::ArrowLeft, egui::Modifiers::ALT, 11);
    assert_eq!(cursor, 6, "a word to the left");
    assert_eq!(app.editor.zoom, zoom);
    assert!(!app.editor.can_step_view(&app.session.prj, true), "no step was made");
}

#[test]
fn delete_completely_leaves_ctrl_delete_to_a_text_field_with_the_keyboard() {
    let (mut app, ctx) = app_with_a_view_left();
    let id = app.session.prj.pages.iter().flat_map(|p| &p.symbols).map(|s| s.id).next().expect("a symbol");
    let page = app.session.prj.pages.iter().position(|p| p.symbols.iter().any(|s| s.id == id)).unwrap();
    app.session.page = page;
    app.editor.selection = std::collections::BTreeSet::from([id]);
    assert!(app.cmd_enabled(Cmd::DeleteCompletely));
    let ctrl = egui::Modifiers { ctrl: true, command: true, ..Default::default() };
    let (text, _) = typed_key(&mut app, &ctx, egui::Key::Delete, ctrl, 0);
    assert!(!text.starts_with("hello"), "the next word went: {text:?}");
    assert!(app.session.prj.pages[page].symbols.iter().any(|s| s.id == id), "the device stays");
}

#[test]
fn ctrl_delete_still_deletes_completely_while_a_checkbox_has_the_keyboard() {
    let (mut app, ctx) = app_with_a_view_left();
    let id = app.session.prj.pages.iter().flat_map(|p| &p.symbols).map(|s| s.id).next().expect("a symbol");
    let page = app.session.prj.pages.iter().position(|p| p.symbols.iter().any(|s| s.id == id)).unwrap();
    app.session.page = page;
    app.editor.selection = std::collections::BTreeSet::from([id]);
    let screen = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0)));
    let mut on = false;
    ctx.run_ui(egui::RawInput { screen_rect: screen, ..Default::default() }, |ui| {
        ui.checkbox(&mut on, tr("Grid")).request_focus();
    })
    .textures_delta
    .clear();
    let ctrl = egui::Modifiers { ctrl: true, command: true, ..Default::default() };
    let event = egui::Event::Key { key: egui::Key::Delete, physical_key: None, pressed: true, repeat: false, modifiers: ctrl };
    let input = egui::RawInput { screen_rect: screen, events: vec![egui::Event::ModifiersChanged(ctrl), event], ..Default::default() };
    ctx.run_ui(input, |ui| {
        assert!(ui.ctx().egui_wants_keyboard_input() && !ui.ctx().text_edit_focused());
        app.command_keys(ui.ctx());
        ui.checkbox(&mut on, tr("Grid"));
    })
    .textures_delta
    .clear();
    assert!(!app.session.prj.pages[page].symbols.iter().any(|s| s.id == id), "no text field: the device went");
}

#[test]
fn view_back_waits_while_the_panel_layout_is_worked_in() {
    let (mut app, ctx) = app_with_a_view_left();
    app.active_doc = Pane::LayoutView;
    let workspace = app.workspace;
    assert!(!app.cmd_enabled(Cmd::ViewBack));
    app.run(&ctx, Cmd::ViewBack);
    assert_eq!((app.active_doc, app.workspace, app.session.page), (Pane::LayoutView, workspace, 0));
    assert!(!app.editor.can_step_view(&app.session.prj, true), "no step was made");
}

/// A frame of the second page (pane 1) on page `i`, as its draw records it.
fn draw_second(app: &mut App, i: usize, t: f64) {
    let slot = app.views.slots.iter_mut().find(|s| s.view == 1).expect("second page");
    slot.editor.fit_pending = false;
    slot.editor.track_view(&app.session.prj, i, t);
}

/// The demo project with its page frozen on page 0, which sent two cross references
/// to the second page: to page 1, then to page 2.
fn frozen_page_with_two_jumps() -> (App, egui::Context) {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.replace_project(openecraft_core::sample::demo_project(), None);
    app.active_doc = Pane::Page;
    app.session.page = 0;
    app.editor.fit_pending = false;
    app.editor.track_view(&app.session.prj, 0, 0.0);
    assert!(!app.cmd_enabled(Cmd::ViewBack));
    app.run(&ctx, Cmd::FreezePage);
    app.goto(1, 0);
    draw_second(&mut app, 1, 3.0);
    app.goto(2, 0);
    draw_second(&mut app, 2, 4.0);
    assert_eq!(app.session.page, 0, "the frozen page stays");
    (app, ctx)
}

fn page_of_second(app: &App) -> Option<u64> {
    app.views_to_store().into_iter().find(|s| s.0 == 1).map(|s| s.1)
}

#[test]
fn view_back_acts_on_the_page_pane_a_frozen_page_sent_a_cross_reference_to() {
    let (mut app, ctx) = frozen_page_with_two_jumps();
    app.views.slots.iter_mut().find(|s| s.view == 1).unwrap().editor.selection.insert(1);
    // View back undoes the jump in the second page, not in the frozen one.
    assert!(app.cmd_enabled(Cmd::ViewBack));
    app.run(&ctx, Cmd::ViewBack);
    assert_eq!(app.session.page, 0);
    assert_eq!(page_of_second(&app), Some(app.session.prj.pages[1].id));
    assert!(app.views.slots.iter().find(|s| s.view == 1).unwrap().editor.selection.is_empty(), "another page: nothing selected");
    draw_second(&mut app, 1, 5.0);
    assert!(app.cmd_enabled(Cmd::ViewForward));
    // Working in another page pane ends it: the frozen page has no view to go back to.
    assert_eq!(app.enter_page_view(Pane::PageView(1), true), None);
    assert_eq!(app.enter_page_view(Pane::Page, true), None);
    assert_eq!(app.views.state.focus, 0);
    assert!(!app.cmd_enabled(Cmd::ViewBack) && !app.cmd_enabled(Cmd::ViewForward));
}

#[test]
fn view_back_leaves_a_closed_second_page_closed() {
    let (mut app, ctx) = frozen_page_with_two_jumps();
    crate::dock::close(&mut app.dock, Pane::PageView(1));
    assert!(!app.cmd_enabled(Cmd::ViewBack), "the frozen page has no view to go back to");
    app.run(&ctx, Cmd::ViewBack);
    assert!(crate::dock::find(&app.dock, Pane::PageView(1)).is_none());
    assert_eq!(page_of_second(&app), Some(app.session.prj.pages[2].id));
}

#[test]
fn a_page_turned_in_the_frozen_page_takes_view_back_again() {
    let (mut app, ctx) = frozen_page_with_two_jumps();
    app.run(&ctx, Cmd::NextPage);
    // Its frame: the page worked in records the turn.
    app.editor.track_view(&app.session.prj, app.session.page, 5.0);
    app.leave_page_view(None);
    app.run(&ctx, Cmd::ViewBack);
    assert_eq!(app.session.page, 0, "the frozen page went back");
    assert_eq!(page_of_second(&app), Some(app.session.prj.pages[2].id), "the second page stays");
}

#[test]
fn view_back_in_the_window_of_another_project_acts_on_its_own_page() {
    let (mut app, ctx) = frozen_page_with_two_jumps();
    app.open_project_window(openecraft_core::sample::demo_project(), None);
    let n = *app.projects.ids().last().unwrap();
    app.activate(n);
    app.active_doc = Pane::Project(n);
    assert!(!app.cmd_enabled(Cmd::ViewBack), "its page has no view left; the jumps of the main project are not its own");
    app.editor.fit_pending = false;
    app.editor.track_view(&app.session.prj, 0, 0.0);
    app.editor.zoom *= 2.0;
    app.editor.track_view(&app.session.prj, 0, 1.0);
    assert!(app.cmd_enabled(Cmd::ViewBack));
    app.run(&ctx, Cmd::ViewBack);
    assert!(app.editor.can_step_view(&app.session.prj, true), "its own page stepped back");
    app.activate(crate::projects::MAIN);
    assert_eq!(page_of_second(&app), Some(app.session.prj.pages[2].id), "the second page of the main project stays");
}
