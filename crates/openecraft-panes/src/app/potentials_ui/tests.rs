use super::*;
use crate::app::testkit::click;
use openecraft_api::Plugins;
use openecraft_core::geom::p;
use openecraft_core::model::{Project, SymbolInst, Wire};

/// F06.12: a potential without a definition is listed with its places; a click shows one or tracks it.
#[test]
fn the_places_of_a_potential_are_shown_and_tracked_with_a_click() {
    let mut prj = Project::default();
    let (symbol, wire) = (prj.new_id(), prj.new_id());
    let pin = prj.symbol("pot_l1").unwrap().pin_world(0, p(100.0, 96.0), 0, false);
    prj.pages[0].symbols.push(SymbolInst { id: symbol, sym: "pot_l1".into(), pos: p(100.0, 96.0), label: "X9".into(), ..Default::default() });
    prj.pages[0].wires.push(Wire { id: wire, a: pin, b: pin + p(0.0, 20.0), ..Default::default() });
    let mut session = Session::new(prj, None);
    let plugins = Plugins::new(Vec::<String>::new());
    session.wait_opened(&plugins);
    session.refresh(&plugins, false);
    let ctx = egui::Context::default();
    // Without the time an opening header takes.
    ctx.all_styles_mut(|s| s.animation_time = 0.0);
    let reference = openecraft_core::index::Loc { page: 0, sym_id: symbol, pos: p(100.0, 96.0) }.reference(&session.prj);
    let draw = &mut |ui: &mut egui::Ui| potentials_pane(&mut session, &[], ui);
    let none = egui::Modifiers::NONE;
    assert_eq!(click(&ctx, "X9 (not defined)", none, draw), Asked::default(), "it opens");
    assert_eq!(click(&ctx, &reference, none, draw), Asked { jump: Some((0, symbol)), ..Default::default() });
    assert_eq!(click(&ctx, "Track potential", none, draw), Asked { track: Some(wire), ..Default::default() });
}
