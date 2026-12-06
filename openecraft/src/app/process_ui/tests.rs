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

fn press() -> openecraft_core::model::Project {
    let press = openecraft_core::sample::EXAMPLES.iter().find(|e| e.key == "pneumatic_press").expect("the press example");
    (press.build)()
}

#[test]
fn synchronize_runs_the_command_as_one_step() {
    let mut prj = press();
    prj.fluid.links.clear();
    let mut session = Session::new(prj, None);
    let mut st = ProcessUi::default();
    let rev = session.history.rev;
    process_action(&mut session, &plugins(), &mut st, Action::Synchronize);
    assert_eq!(session.history.rev, rev + 1);
    assert!(electrofluid::linked(&session.prj, "-QM1").iter().any(|t| t == "-MB1"), "{}", st.message);
    session.undo();
    assert!(session.prj.fluid.links.is_empty());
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
    let mut session = Session::new(press(), None);
    let open = openecraft_core::netlist::Netlist::build(&session.prj, false);
    let name = fluid::fluid_nets(&session.prj, &open).into_iter().next().expect("the press has hoses").net;
    let net = open.nets.iter().find(|n| n.name == name).unwrap().clone();
    let steps = session.history.undo_steps();
    let wire = |s: &Session| net.wires.iter().map(|(pi, id)| s.prj.pages[*pi].wires.iter().find(|w| w.id == *id).unwrap().clone()).collect::<Vec<_>>();
    let start = wire(&session);
    let props = |color: &str| HoseProps { medium: start[0].medium, size: start[0].cross_section.clone(), color: color.into(), length: start[0].length, hose: start[0].hose.clone() };
    // Frames of typing: the ops stay open, one step with one op per wire at the commit.
    for (color, number) in [("B", "H"), ("BU", "H 9"), ("light blue ", " H 9")] {
        let p = props(color);
        let ops = wire_ops(&session.prj, &net, |w| set_hose(w, Some(&p), Some(number)));
        assert_eq!(ops.len(), net.wires.len());
        session.apply_ops(ops).unwrap();
    }
    assert!(wire_ops(&session.prj, &net, |w| set_hose(w, Some(&props("light blue")), Some("H 9"))).is_empty(), "nothing to change");
    assert!(session.commit(true));
    assert_eq!(session.history.undo_steps(), steps + 1);
    assert_eq!(session.history.log().entries().last().unwrap().txn.ops.len(), net.wires.len(), "one op per wire");
    assert!(wire(&session).iter().all(|w| w.color == "light blue" && w.number == "H 9" && w.number_fixed));
    session.undo();
    assert_eq!(wire(&session), start);
}

#[test]
fn the_hose_form_sets_what_changed() {
    let mut w = Wire { number: "H1".into(), number_fixed: true, color: "BK".into(), ..Default::default() };
    let p = HoseProps { medium: Some(Medium::ALL[0]), size: " 8 mm ".into(), color: "light blue".into(), length: 2.5, hose: None };
    // The colour alone keeps the number.
    set_hose(&mut w, Some(&p), None);
    assert_eq!((w.color.as_str(), w.cross_section.as_str(), w.length, w.number.as_str(), w.number_fixed), ("light blue", "8 mm", 2.5, "H1", true));
    // An empty number is no fixed number; the properties stay.
    set_hose(&mut w, None, Some("  "));
    assert_eq!((w.number.as_str(), w.number_fixed, w.color.as_str()), ("", false, "light blue"));
    set_hose(&mut w, None, Some(" H 9 "));
    assert_eq!((w.number.as_str(), w.number_fixed), ("H 9", true));
}

#[test]
fn tags_are_the_words_of_the_text() {
    assert_eq!(parse_tags(" -MB1  -MB2 "), ["-MB1", "-MB2"]);
    assert_eq!(parse_tags("-MB1 "), ["-MB1"]);
    assert!(parse_tags("  ").is_empty());
}

#[test]
fn a_focused_field_keeps_the_text_as_typed() {
    let ctx = egui::Context::default();
    let id = std::cell::Cell::new(egui::Id::NULL);
    let frame = |ctx: &egui::Context, value: &str, focus: bool| {
        let mut out = None;
        ctx.run_ui(Default::default(), |ui| {
            let (r, typed) = typed_text(ui, "field", value, |t| parse_tags(t).join(" "), "", 90.0);
            if focus {
                r.request_focus();
            }
            id.set(r.id);
            out = typed;
        })
        .drop_without_applying_deltas();
        out
    };
    frame(&ctx, "-MB1", true);
    frame(&ctx, "-MB1", true);
    // What the user typed this far: the project holds the tags, the field the text.
    ctx.data_mut(|d| d.insert_temp(id.get().with("typed"), "-MB1 ".to_string()));
    frame(&ctx, "-MB1", true);
    assert_eq!(ctx.data(|d| d.get_temp::<String>(id.get().with("typed"))).as_deref(), Some("-MB1 "), "shown as typed while focused");
    // The project changed under the field (undo, a change from elsewhere): its value is shown, not what was typed for the old one.
    frame(&ctx, "-MB2", true);
    assert_eq!(ctx.data(|d| d.get_temp::<String>(id.get().with("typed"))).as_deref(), Some("-MB2"), "the typed text gives way to another value");
    ctx.memory_mut(|m| m.surrender_focus(id.get()));
    frame(&ctx, "-MB1", false);
    assert_eq!(ctx.data(|d| d.get_temp::<String>(id.get().with("typed"))), None, "dropped without the focus");
}
