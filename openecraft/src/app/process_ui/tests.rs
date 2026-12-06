use super::*;

fn plugins() -> Plugins {
    Plugins::new(Vec::<String>::new())
}

#[test]
fn the_pane_draws_every_tab_without_asking_the_app() {
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let plugins = plugins();
    let rev = session.history.rev;
    let ctx = egui::Context::default();
    for tab in [Tab::Hoses, Tab::Groups, Tab::ElectroFluid, Tab::Loops] {
        let mut st = ProcessUi { tab, ..Default::default() };
        let mut out = ProcessOut::default();
        ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900., 700.))), ..Default::default() }, |ui| {
            out = process_pane(&mut session, &plugins, &mut st, ui);
        })
        .drop_without_applying_deltas();
        assert!(out.report.is_none() && out.jump.is_none());
        assert!(!session.has_open_ops(), "drawing writes nothing");
    }
    assert_eq!(session.history.rev, rev);
}

#[test]
fn each_action_is_one_undo_step() {
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let plugins = plugins();
    let mut st = ProcessUi::default();
    let start = (session.prj.fluid.clone(), session.prj.pct_loops.clone());
    let mut rev = session.history.rev;
    for action in [Action::AddGroup, Action::AddLoop, Action::DefineLoop("900".into()), Action::RemoveLoop("900".into()), Action::RemoveGroup(0)] {
        let before = (session.prj.fluid.clone(), session.prj.pct_loops.clone());
        process_action(&mut session, &plugins, &mut st, action.clone());
        assert_eq!(session.history.rev, rev + 1, "{action:?}");
        assert_ne!((session.prj.fluid.clone(), session.prj.pct_loops.clone()), before, "{action:?}");
        rev = session.history.rev;
    }
    assert!(session.prj.fluid.groups.is_empty());
    assert_eq!(session.prj.pct_loops.len(), start.1.len() + 1);
    for _ in 0..5 {
        session.undo();
    }
    assert_eq!((session.prj.fluid.clone(), session.prj.pct_loops.clone()), start);
}

#[test]
fn typing_stays_open_and_becomes_one_step() {
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let plugins = plugins();
    let mut st = ProcessUi::default();
    let start = session.prj.fluid.clone();
    let rev = session.history.rev;
    for c in ["A", "B"] {
        let mut f = session.prj.fluid.clone();
        f.color.push_str(c);
        open_fluid(&mut session, f);
    }
    assert!(session.has_open_ops());
    assert_eq!(session.history.rev, rev);
    // An action commits the typing first: two steps.
    process_action(&mut session, &plugins, &mut st, Action::AddGroup);
    assert_eq!(session.history.rev, rev + 2);
    session.undo();
    assert_eq!(session.prj.fluid.color, format!("{}AB", start.color));
    session.undo();
    assert_eq!(session.prj.fluid, start);
}

#[test]
fn synchronize_runs_the_command_as_one_step() {
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let mut st = ProcessUi::default();
    let rev = session.history.rev;
    process_action(&mut session, &plugins(), &mut st, Action::Synchronize);
    assert!(!st.message.is_empty());
    assert!(session.history.rev <= rev + 1, "one step at most");
    // With the plugin switched off the pane says so and changes nothing.
    let mut off = plugins();
    off.set_enabled("process", false);
    let rev = session.history.rev;
    process_action(&mut session, &off, &mut st, Action::Synchronize);
    assert_eq!(st.message, tr("The plugin of process engineering is switched off"));
    assert_eq!(session.history.rev, rev);
}

#[test]
fn hose_properties_change_the_wires_in_one_step() {
    let press = openecraft_core::sample::EXAMPLES.iter().find(|e| e.key == "pneumatic_press").expect("the press example");
    let mut session = Session::new((press.build)(), None);
    let open = openecraft_core::netlist::Netlist::build(&session.prj, false);
    let open = &open;
    let name = fluid::fluid_nets(&session.prj, open).into_iter().next().expect("the press has hoses").net;
    let net = open.nets.iter().find(|n| n.name == name).unwrap().clone();
    let rev = session.history.rev;
    let wire = |s: &Session| net.wires.iter().map(|(pi, id)| s.prj.pages[*pi].wires.iter().find(|w| w.id == *id).unwrap().clone()).collect::<Vec<_>>();
    let start = wire(&session);
    // Two frames of typing: the ops stay open, one step at the commit.
    for color in ["B", "BU"] {
        let ops = wire_ops(&session.prj, &net, |w| {
            w.color = color.into();
            w.number = "H9".into();
            w.number_fixed = true;
        });
        assert_eq!(ops.len(), net.wires.len());
        session.apply_ops(ops).unwrap();
    }
    assert!(wire_ops(&session.prj, &net, |w| w.color = "BU".into()).is_empty(), "nothing to change");
    assert_eq!(session.history.rev, rev);
    session.commit(true);
    assert_eq!(session.history.rev, rev + 1);
    assert!(wire(&session).iter().all(|w| w.color == "BU" && w.number == "H9" && w.number_fixed));
    session.undo();
    assert_eq!(wire(&session), start);
}
