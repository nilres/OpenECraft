use super::*;
// uses of the module
use crate::dock::PeekInput;
use eframe::Storage as _;

fn app() -> (App, egui::Context) {
    let ctx = egui::Context::default();
    let app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    (app, ctx)
}

/// The app with the properties hidden to the right edge.
fn hidden_properties() -> (App, egui::Context) {
    let (mut app, ctx) = app();
    app.active_pane = Some(Pane::Properties);
    app.run(&ctx, Cmd::HidePane);
    assert!(app.shell.hidden.contains(Pane::Properties));
    assert!(crate::dock::find(&app.dock, Pane::Properties).is_none());
    (app, ctx)
}

/// The storage of eframe in memory.
#[derive(Default)]
struct Memory(HashMap<String, String>);

impl eframe::Storage for Memory {
    fn get_string(&self, key: &str) -> Option<String> {
        self.0.get(key).cloned()
    }

    fn set_string(&mut self, key: &str, value: String) {
        self.0.insert(key.to_string(), value);
    }

    fn remove_string(&mut self, key: &str) {
        self.0.remove(key);
    }

    fn flush(&mut self) {}
}

#[test]
fn a_hidden_pane_is_not_docked_as_well_when_the_stored_tree_is_unreadable() {
    let (mut app, ctx) = hidden_properties();
    let mut storage = Memory::default();
    eframe::App::save(&mut app, &mut storage);
    storage.set_string(crate::dock::STORAGE_KEY, "not a tree".into());
    let mut cc = eframe::CreationContext::_new_kittest(ctx);
    cc.storage = Some(&storage);
    let app = App::new(&cc);
    assert!(crate::dock::find(&app.dock, Pane::Properties).is_some(), "the default tree has it");
    assert!(!app.shell.hidden.contains(Pane::Properties));
}

#[test]
fn a_symbol_tool_leaves_hidden_properties_on_their_edge() {
    let (mut app, _ctx) = hidden_properties();
    app.show_symbol_tool_properties();
    assert_eq!(app.peek.pane(), None, "not popped open");
    assert!(crate::dock::find(&app.dock, Pane::Properties).is_none());
}

#[test]
fn a_hidden_pane_does_not_float_as_well() {
    let (mut app, ctx) = hidden_properties();
    app.floating.push(Pane::Properties);
    app.floating_panes(&ctx);
    assert!(!app.floating.contains(&Pane::Properties));
}

#[test]
fn showing_a_hidden_pane_shows_it_over_the_dock_and_dock_pane_puts_it_back() {
    let (mut app, ctx) = hidden_properties();
    app.show_pane(Pane::Properties);
    assert_eq!(app.peek.pane(), Some(Pane::Properties));
    assert!(app.pane_shown(Pane::Properties));
    app.run(&ctx, Cmd::DockPane);
    assert!(crate::dock::find(&app.dock, Pane::Properties).is_some());
    assert!(!app.shell.hidden.contains(Pane::Properties));
    assert_eq!(app.peek.pane(), None);
}

#[test]
fn escape_closes_the_hidden_pane_shown_before_a_dialog_below_it() {
    let (mut app, ctx) = hidden_properties();
    app.show_pane(Pane::Properties);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400., 900.));
    app.dock_rect = screen;
    let idx = std::mem::take(&mut app.session.index);
    // A dialog window, then the hidden pane over it.
    let dialog = egui::Id::unique("a dialog");
    ctx.run_ui(egui::RawInput { screen_rect: Some(screen), ..Default::default() }, |ui| {
        egui::Window::new("Dialog").id(dialog).show(ui.ctx(), |ui| ui.label("…"));
        app.edge_peek(ui.ctx(), &idx, PeekInput::default());
    })
    .drop_without_applying_deltas();
    app.session.index = idx;
    let esc = egui::Event::Key { key: Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE };
    ctx.run_ui(egui::RawInput { screen_rect: Some(screen), events: vec![esc], ..Default::default() }, |ui| app.command_keys(ui.ctx())).drop_without_applying_deltas();
    assert_eq!(app.peek.pane(), None, "the pane on top closes");
    assert!(app.shell.hidden.contains(Pane::Properties), "and stays hidden");
}

#[test]
fn a_window_opened_over_the_hidden_pane_shown_stays_above_it() {
    let (mut app, ctx) = hidden_properties();
    app.show_pane(Pane::Properties);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400., 900.));
    app.dock_rect = screen;
    let idx = std::mem::take(&mut app.session.index);
    // The pane, then a dialog opened from it, then both drawn on.
    let dialog = egui::Id::unique("a dialog over the pane");
    for with_dialog in [false, true, true] {
        ctx.run_ui(egui::RawInput { screen_rect: Some(screen), ..Default::default() }, |ui| {
            app.edge_peek(ui.ctx(), &idx, PeekInput::default());
            if with_dialog {
                egui::Window::new("Dialog").id(dialog).show(ui.ctx(), |ui| ui.label("…"));
            }
        })
        .drop_without_applying_deltas();
    }
    app.session.index = idx;
    assert_eq!(app.peek.pane(), Some(Pane::Properties));
    let order: Vec<egui::Id> = ctx.memory(|m| m.layer_ids().filter(|l| l.order == egui::Order::Middle).map(|l| l.id).collect());
    assert_eq!(order.last(), Some(&dialog), "{order:?}");
}

#[test]
fn find_shows_a_find_pane_hidden_to_an_edge() {
    let (mut app, ctx) = app();
    let find = Pane::Tool(ToolPane::Find);
    app.show_pane(find);
    app.active_pane = Some(find);
    app.run(&ctx, Cmd::HidePane);
    assert!(app.shell.hidden.contains(find));
    assert_eq!(app.peek.pane(), None);
    app.run(&ctx, Cmd::Find);
    assert_eq!(app.peek.pane(), Some(find), "shown over the dock");
    assert!(app.shell.hidden.contains(find), "and still hidden");
}
