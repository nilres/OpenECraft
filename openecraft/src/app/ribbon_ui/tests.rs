use super::*;
use openecraft_api::{Info, Origin, Plugin, Registry, Text};

/// An external plugin with ribbon buttons for its command in `groups`, nine in each.
struct Buttons(&'static str, Vec<&'static str>);

impl Plugin for Buttons {
    fn info(&self) -> Info {
        Info { id: self.0.into(), name: Text::Owned(format!("Plugin {}", self.0)), version: "1".into(), description: Text::Owned(String::new()) }
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        let command = format!("tidy_{}", self.0);
        reg.command(command.clone(), Text::Owned(String::new()), vec![], |_, _| Ok(serde_json::Value::Null));
        for group in &self.1 {
            for i in 0..9 {
                reg.ribbon_button(command.clone(), Text::Owned(format!("Tidy the names {i}")), Text::Owned(group.to_string()));
            }
        }
        Ok(())
    }
}

fn app(plugins: Vec<Buttons>) -> (App, egui::Context) {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    for p in plugins {
        let dir = Origin::External(p.0.into());
        app.plugins.add(&p, dir).unwrap();
    }
    app.ribbon.tab = TabId::Plugins;
    app.backstage = None;
    (app, ctx)
}

/// The texts of the ribbon in a window `width` wide with their right edges, after the frames that measure the groups.
fn ribbon_texts(app: &mut App, ctx: &egui::Context, width: f32) -> Vec<(String, f32)> {
    let mut texts = Vec::new();
    for _ in 0..4 {
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 900.0))), ..Default::default() };
        let out = ctx.run_ui(input, |ui| {
            egui::Panel::top("ribbon_test").show(ui, |ui| app.ribbon_bar(ui));
        });
        let text = |s: &egui::epaint::ClippedShape| if let egui::Shape::Text(t) = &s.shape { Some((t.galley.text().to_string(), t.pos.x + t.galley.rect.max.x)) } else { None };
        texts = out.shapes.iter().filter_map(text).collect();
        out.drop_without_applying_deltas();
    }
    texts
}

#[test]
fn ribbon_buttons_are_grouped_and_go_with_their_plugin() {
    let (mut app, _) = app(vec![Buttons("one", vec!["Names", ""]), Buttons("two", vec!["Names"])]);
    let groups = |app: &App| app.ribbon_button_groups().into_iter().map(|(g, b)| (g, b.len())).collect::<Vec<_>>();
    assert_eq!(groups(&app), [("Names".to_string(), 18), ("Plugin one".to_string(), 9)], "a group of two plugins, and the one named after its plugin");
    app.plugins.set_enabled("one", false);
    assert_eq!(groups(&app), [("Names".to_string(), 9)]);
    assert!(app.ribbon_button_groups()[0].1.iter().all(|(_, c)| c.name == "tidy_two"));
}

#[test]
fn ribbon_buttons_that_do_not_fit_fold_into_a_menu() {
    let (mut app, ctx) = app(vec![Buttons("one", vec!["First", "Second", "Third", "Fourth"])]);
    let buttons = |t: &[(String, f32)]| t.iter().filter(|(t, _)| t.starts_with("Tidy the names")).count();
    let wide = ribbon_texts(&mut app, &ctx, 4000.0);
    assert_eq!(buttons(&wide), 36, "everything fits");
    let narrow = ribbon_texts(&mut app, &ctx, 1300.0);
    assert!(buttons(&narrow) < 36, "groups are folded");
    for title in ["First", "Second", "Third", "Fourth", tr("Installed plugins")] {
        let right = narrow.iter().find(|(t, _)| t == title).unwrap_or_else(|| panic!("{title} is not drawn")).1;
        assert!(right <= 1300.0, "{title} ends at {right}");
    }
    assert_eq!(buttons(&ribbon_texts(&mut app, &ctx, 4000.0)), 36, "they come back with the room");
}

/// A frame of the ribbon with `events` as the window draws it, and its texts with their places.
fn ribbon_frame(app: &mut App, ctx: &egui::Context, width: f32, events: Vec<egui::Event>) -> Vec<(String, egui::Pos2)> {
    let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 900.0))), events, ..Default::default() };
    let out = ctx.run_ui(input, |ui| {
        app.key_tips(ui.ctx());
        egui::Panel::top("ribbon_test").show(ui, |ui| app.ribbon_bar(ui));
    });
    let text = |s: &egui::epaint::ClippedShape| if let egui::Shape::Text(t) = &s.shape { Some((t.galley.text().to_string(), t.visual_bounding_rect().center())) } else { None };
    let texts = out.shapes.iter().filter_map(text).collect();
    out.drop_without_applying_deltas();
    texts
}

/// Clicks `text`, the last one drawn: the press and the release in frames of their own.
#[track_caller]
fn click(app: &mut App, ctx: &egui::Context, width: f32, text: &str) {
    for _ in 0..3 {
        ribbon_frame(app, ctx, width, Vec::new());
    }
    let texts = ribbon_frame(app, ctx, width, Vec::new());
    let pos = texts.iter().rev().find(|(t, _)| t == text).unwrap_or_else(|| panic!("{text} is not drawn: {texts:?}")).1;
    press(app, ctx, width, pos);
}

fn press(app: &mut App, ctx: &egui::Context, width: f32, pos: egui::Pos2) {
    let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    for events in [vec![egui::Event::PointerMoved(pos)], vec![button(true)], vec![button(false)], Vec::new(), Vec::new()] {
        ribbon_frame(app, ctx, width, events);
    }
}

#[test]
fn the_commands_of_a_minimized_ribbon_can_be_clicked() {
    // Issue #2783: the press hid the ribbon before the release reached the button.
    let (mut app, ctx) = app(Vec::new());
    app.ribbon.tab = TabId::Insert;
    app.shell.ribbon_minimized = true;
    click(&mut app, &ctx, 3000.0, tr("Home"));
    assert_eq!(app.ribbon.tips, Some(Tips::Commands(TabId::Home)));
    click(&mut app, &ctx, 3000.0, tr("Find a command…"));
    assert!(app.search.is_open(), "the command ran");
    assert_eq!(app.ribbon.tips, None, "the ribbon goes after the command");
    // A press beside it hides it.
    click(&mut app, &ctx, 3000.0, tr("Home"));
    press(&mut app, &ctx, 3000.0, egui::pos2(1500.0, 700.0));
    assert_eq!(app.ribbon.tips, None);
}

#[test]
fn the_menus_of_a_minimized_ribbon_open_and_stay() {
    let (mut app, ctx) = app(Vec::new());
    app.workspace = Workspace::Panel;
    app.ribbon.tab = TabId::Home;
    app.shell.ribbon_minimized = true;
    let width = 900.0;
    click(&mut app, &ctx, width, tr(ribbon::tab(TabId::LayoutSpace).title));
    click(&mut app, &ctx, width, tr("View"));
    assert!(egui::Popup::is_any_open(&ctx), "the folded group shows its menu");
    assert_eq!(app.ribbon.tips, Some(Tips::Commands(TabId::LayoutSpace)));
    // A command of the menu runs, and the ribbon goes with the menu.
    let on = app.cmd_checked(Cmd::Layout3d);
    click(&mut app, &ctx, width, tr(commands::def(Cmd::Layout3d).title));
    assert_ne!(app.cmd_checked(Cmd::Layout3d), on, "the command ran");
    ribbon_frame(&mut app, &ctx, width, Vec::new());
    assert!(!egui::Popup::is_any_open(&ctx) && app.ribbon.tips.is_none());
}

/// The panel buttons at the right end of the tab row took the clicks on the last tab of a narrow window.
#[test]
fn no_button_lies_over_the_tabs_of_a_narrow_window() {
    for width in [900.0, 950.0, 1000.0, 1100.0, 1300.0] {
        let (mut app, ctx) = app(Vec::new());
        app.workspace = Workspace::Panel;
        app.ribbon.tab = TabId::Home;
        app.shell.ribbon_minimized = true;
        click(&mut app, &ctx, width, tr(ribbon::tab(TabId::LayoutSpace).title));
        assert_eq!(app.ribbon.tab, TabId::LayoutSpace, "the tab is clicked at {width}");
    }
}
