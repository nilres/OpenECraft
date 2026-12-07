use super::*;
// uses of the module
use super::super::App;
use openecraft_core::symbols::{self};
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
