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
    assert_eq!(click(&ctx, "Place symbol", none, draw), Asked { place: Some("X9".into()), ..Default::default() });
    assert_eq!(click(&ctx, "Track potential", none, draw), Asked { track: Some((wire, Extent::Potential)), ..Default::default() });
}

/// F06.12: below a potential its nets are listed; a click shows a net or tracks it.
#[test]
fn the_nets_of_a_potential_are_shown_and_tracked_with_a_click() {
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
    ctx.all_styles_mut(|s| s.animation_time = 0.0);
    let shown = {
        let net = session.analysis.open.net_of_wire(wire).unwrap();
        let points: Vec<String> = net.pins.iter().map(|q| openecraft_core::netlist::pin_designation(&session.prj, *q)).collect();
        [openecraft_core::wirenum::number_of(&session.prj, net), points.join(" – ")].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join("  ")
    };
    let draw = &mut |ui: &mut egui::Ui| potentials_pane(&mut session, &[], ui);
    let none = egui::Modifiers::NONE;
    click(&ctx, "X9 (not defined)", none, draw);
    assert_eq!(click(&ctx, "Nets: 1", none, draw), Asked::default(), "it opens");
    assert_eq!(click(&ctx, &shown, none, draw), Asked { jump: Some((0, wire)), ..Default::default() });
}

/// D-06-1: the switch says how many connections change, waits for the answer and is one undo step.
#[test]
fn passing_the_defaults_on_asks_first_and_is_one_step() {
    let mut prj = openecraft_core::sample::demo_project();
    prj.potentials.clear();
    prj.potentials.extend(["L1", "L2", "L3", "N", "PE", "+24V", "0V"].map(|n| PotentialDef { name: n.into(), ..Default::default() }));
    let mut session = Session::new(prj, None);
    let plugins = Plugins::new(Vec::<String>::new());
    session.wait_opened(&plugins);
    session.refresh(&plugins, false);
    let ctx = egui::Context::default();
    let n = potentials::changed_by_defaults(&session.prj, true);
    assert!(n > 0);
    let (switch, none) = ("Pass on through the potentials", egui::Modifiers::NONE);
    click(&ctx, switch, none, &mut |ui| potentials_pane(&mut session, &[], ui));
    let rev = session.history.rev;
    assert!(!session.prj.wire_defaults.through_potentials, "it asks first");
    click(&ctx, &format!("Connections that get other values: {n}"), none, &mut |ui| potentials_pane(&mut session, &[], ui));
    click(&ctx, "Cancel", none, &mut |ui| potentials_pane(&mut session, &[], ui));
    assert!(!session.prj.wire_defaults.through_potentials && session.history.rev == rev);
    click(&ctx, switch, none, &mut |ui| potentials_pane(&mut session, &[], ui));
    click(&ctx, "Change them", none, &mut |ui| potentials_pane(&mut session, &[], ui));
    assert!(session.prj.wire_defaults.through_potentials);
    assert_eq!(session.history.rev, rev + 1, "one step");
    session.undo();
    assert!(!session.prj.wire_defaults.through_potentials);
}
