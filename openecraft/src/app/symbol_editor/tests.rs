use super::*;
// uses of the module
use super::super::App;
use openecraft_core::symbols::{self, PictureSource};
use openecraft_core::symlib;
use egui::vec2;

#[test]
fn a_symbol_made_from_a_picture_is_shown_whole() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    // The canvas was zoomed in and panned elsewhere before.
    (app.symed.zoom, app.symed.pan) = (40.0, vec2(300.0, -200.0));
    let svg = r#"<svg viewBox="0 0 20 10"><rect x="0" y="0" width="20" height="10" fill="none" stroke="black"/></svg>"#;
    app.symbol_image_loaded(&ctx, "board.svg", svg.as_bytes());
    let se = &app.symed;
    let u = app.session.prj.symbols.iter().find(|u| se.sel.as_ref() == Some(&u.key)).expect("selected");
    let b = symbols::bounds_of(&u.prims, u.pins.iter().map(|pin| pin.pos));
    for q in [b.min, b.max] {
        let s = CANVAS / 2.0 + se.pan + vec2(q.x, q.y) * se.zoom;
        assert!((0.0..=CANVAS.x).contains(&s.x) && (0.0..=CANVAS.y).contains(&s.y), "{q:?} at {s:?}");
    }
    assert!((b.max.x - b.min.x) * se.zoom > CANVAS.x / 2.0);
}

fn app_with_symbols() -> (egui::Context, App) {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    let mut prj = openecraft_core::sample::demo_project();
    prj.symbols.clear();
    let def = symbols::library().first().expect("a built-in symbol");
    let u = symlib::from_def(def, &prj.symbols);
    prj.symbols.push(u);
    let mut pic = prj.symbols[0].clone();
    pic.key = "picture".into();
    pic.prims.push(Prim::PartPicture { corners: [p(-4.0, -4.0), p(4.0, -4.0), p(4.0, 4.0), p(-4.0, 4.0)], source: PictureSource::Part(1), name: String::new(), data: Default::default() });
    prj.symbols.push(pic);
    app.replace_project(prj, None);
    app.session.commit(true);
    (ctx, app)
}

fn frame(app: &mut App, ctx: &egui::Context) {
    let input = egui::RawInput { time: Some(0.0), screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400., 1000.))), ..Default::default() };
    ctx.run_ui(input, |ui| app.symbol_editor_pane(ui)).drop_without_applying_deltas();
}

/// Runs `act`, checks it was one undo step with the name `command` that undoes and redoes exactly.
fn one_step(app: &mut App, command: &str, act: impl FnOnce(&mut App)) {
    let (before, rev) = (app.session.prj.clone(), app.session.history.rev);
    let told = app.messages.len();
    act(app);
    assert_eq!(app.messages.len(), told, "{command} refused");
    assert_eq!(app.session.history.rev, rev + 1, "{command} is one undo step");
    assert_eq!(app.session.history.log().entries().last().unwrap().txn.command, command);
    let after = app.session.prj.clone();
    assert_ne!(after, before);
    app.session.undo();
    assert_eq!(app.session.prj, before, "{command} undone");
    app.session.redo();
    assert_eq!(app.session.prj, after, "{command} redone");
}

#[test]
fn drawing_the_pane_writes_nothing() {
    let (ctx, mut app) = app_with_symbols();
    let (prj, rev) = (app.session.prj.clone(), app.session.history.rev);
    frame(&mut app, &ctx);
    frame(&mut app, &ctx);
    assert!(!app.session.has_open_ops());
    assert_eq!((app.session.prj.clone(), app.session.history.rev), (prj, rev));
}

fn file() -> openecraft_core::document::Document {
    openecraft_core::document::Document { name: "a.png".into(), data: "AAAA".to_string().into() }
}

#[test]
fn each_library_action_is_one_named_undo_step() {
    let (ctx, mut app) = app_with_symbols();
    let key = app.session.prj.symbols[0].key.clone();
    one_step(&mut app, "copy_user_symbol", |app| app.symbol_step(&ctx, Step::Copy { index: 0, key }));
    assert_eq!(app.session.prj.symbols.len(), 3);
    assert_eq!(app.symed.sel.as_ref(), Some(&app.session.prj.symbols[2].key));
    let copy = app.session.prj.symbols[2].key.clone();
    one_step(&mut app, "remove_user_symbol", |app| app.symbol_step(&ctx, Step::Remove { index: 2, key: copy }));
    // New and Copy built-in: the symbols the pane builds while it is drawn.
    for (command, name) in [("new_user_symbol", "Symbol"), ("copy_builtin_symbol", "Built-in")] {
        let mut u = UserSymbol::default();
        u.name = name.into();
        u.key = symlib::new_key(&app.session.prj.symbols, &u.name);
        let key = u.key.clone();
        one_step(&mut app, command, |app| app.symbol_step(&ctx, Step::Add { command, symbol: Box::new(u) }));
        assert_eq!(app.symed.sel, Some(key));
    }
    let svg = r#"<svg viewBox="0 0 20 10"><rect x="0" y="0" width="20" height="10"/></svg>"#;
    let u = openecraft_core::symbol_image::symbol(&app.session.prj.symbols, "board", "board.svg", svg.as_bytes(), openecraft_core::symbol_image::WIDTH, None, Vec::new()).unwrap();
    one_step(&mut app, "create_symbol_from_image", |app| app.symbol_step(&ctx, Step::Add { command: "create_symbol_from_image", symbol: Box::new(u) }));
}

#[test]
fn the_fallback_image_goes_to_the_part_picture_chosen_when_the_dialog_opened() {
    let (ctx, mut app) = app_with_symbols();
    let prim = app.session.prj.symbols[1].prims.len() - 1;
    app.symed.picture_target = Some(("picture".into(), prim));
    one_step(&mut app, "set_part_picture", |app| app.symbol_picture_loaded(&ctx, file()));
    let Prim::PartPicture { name, data, .. } = &app.session.prj.symbols[1].prims[prim] else { panic!("part picture") };
    assert_eq!((name.as_str(), data.as_str()), ("a.png", "AAAA"));
    assert!(app.symed.picture_target.is_none());
}

#[test]
fn a_part_picture_removed_while_the_dialog_was_open_is_refused() {
    let (ctx, mut app) = app_with_symbols();
    let prim = app.session.prj.symbols[1].prims.len() - 1;
    app.symed.picture_target = Some(("picture".into(), prim));
    app.session.edit(openecraft_core::engine::Origin::Editor, "remove_prim", |prj| { prj.symbols[1].prims.truncate(prim); });
    let (prj, rev, told) = (app.session.prj.clone(), app.session.history.rev, app.messages.len());
    app.symbol_picture_loaded(&ctx, file());
    assert_eq!(app.messages.len(), told + 1, "an error is told");
    assert_eq!((app.session.prj.clone(), app.session.history.rev), (prj, rev));
    // No dialog was opened for it either: told, not silent.
    app.symbol_picture_loaded(&ctx, file());
    assert_eq!(app.messages.len(), told + 2);
    assert_eq!(app.session.history.rev, rev);
}

#[test]
fn a_symbol_still_placed_is_not_removed() {
    let (ctx, mut app) = app_with_symbols();
    let key = app.session.prj.symbols[0].key.clone();
    app.session.edit(openecraft_core::engine::Origin::Editor, "place", |prj| prj.pages[0].symbols.push(openecraft_core::model::SymbolInst { sym: key.clone(), ..Default::default() }));
    assert_eq!(symlib::usage(&app.session.prj, &key), 1);
    let (prj, rev, told) = (app.session.prj.clone(), app.session.history.rev, app.messages.len());
    app.symbol_step(&ctx, Step::Remove { index: 0, key });
    assert_eq!(app.messages.len(), told + 1);
    assert_eq!((app.session.prj.clone(), app.session.history.rev), (prj, rev));
}

#[test]
fn a_stale_target_is_refused_and_changes_nothing() {
    let (ctx, mut app) = app_with_symbols();
    let file = file;
    let stale = vec![
        Step::Copy { index: 0, key: "other".into() },
        Step::Copy { index: 9, key: "other".into() },
        Step::Remove { index: 1, key: "other".into() },
        Step::PartPicture { key: "gone".into(), prim: 0, file: file() },
        Step::PartPicture { key: "picture".into(), prim: 0, file: file() },
        Step::PartPicture { key: "picture".into(), prim: 99, file: file() },
    ];
    for step in stale {
        let (prj, rev, told) = (app.session.prj.clone(), app.session.history.rev, app.messages.len());
        app.symbol_step(&ctx, step);
        assert_eq!(app.messages.len(), told + 1, "an error is told");
        assert_eq!((app.session.prj.clone(), app.session.history.rev), (prj, rev));
    }
}

fn canvas_after_frame(width: f32, height: f32) -> egui::Vec2 {
    let (ctx, mut app) = app_with_symbols();
    let input = egui::RawInput { time: Some(0.0), screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, height))), ..Default::default() };
    ctx.run_ui(input, |ui| app.symbol_editor_pane(ui)).drop_without_applying_deltas();
    app.symed.view
}

#[test]
fn the_canvas_grows_with_the_window() {
    let (small, large) = (canvas_after_frame(900.0, 600.0), canvas_after_frame(1800.0, 1200.0));
    assert!(large.x > small.x + 500.0 && large.y > small.y + 300.0, "{small:?} -> {large:?}");
    assert!(large.x > CANVAS.x && large.y > CANVAS.y);
}
