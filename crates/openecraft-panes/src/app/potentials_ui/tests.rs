use super::*;
use crate::app::testkit::click;
use openecraft_api::Plugins;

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
