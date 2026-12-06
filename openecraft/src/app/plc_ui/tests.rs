use super::*;

#[test]
fn the_pane_writes_one_undo_step_per_action() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.replace_project(openecraft_core::sample::demo_project(), None);
    let start = app.session.prj.plc.clone();
    app.plc_action(&ctx, Action::Auto);
    let configured = app.session.prj.plc.clone();
    assert_eq!(configured.stations.len(), 1);
    // Typing in the station form over several frames: the edit stays open until the commit.
    for c in ["A", "B"] {
        let mut hw = app.session.prj.plc.clone();
        hw.stations[0].comment.push_str(c);
        app.plc_open_edit(hw);
    }
    // An action before that commit: the typing becomes a step of its own first.
    app.plc_action(&ctx, Action::AddStation);
    assert_eq!(app.session.prj.plc.stations[1].name, "PLC2");
    app.plc_ui.new_a = PortRef::new("PLC1", "X1 P1");
    app.plc_ui.new_b = PortRef::new("PLC2", "X1 P1");
    app.plc_action(&ctx, Action::Connect);
    let connected = app.session.prj.plc.clone();
    assert_eq!(connected.connections.len(), 1);
    app.plc_action(&ctx, Action::Disconnect(0));
    assert!(app.session.prj.plc.connections.is_empty());
    app.session.undo();
    assert_eq!(app.session.prj.plc, connected);
    app.session.undo();
    app.session.undo();
    assert_eq!(app.session.prj.plc.stations.len(), 1);
    assert_eq!(app.session.prj.plc.stations[0].comment, "AB");
    app.session.undo();
    assert_eq!(app.session.prj.plc, configured);
    app.session.undo();
    assert_eq!(app.session.prj.plc, start);
}

#[test]
fn a_command_of_another_pane_keeps_the_open_edit() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.replace_project(openecraft_core::sample::demo_project(), None);
    app.plc_action(&ctx, Action::Auto);
    let configured = app.session.prj.plc.clone();
    let mut hw = configured.clone();
    hw.stations[0].comment = "typed".into();
    app.plc_open_edit(hw);
    let command = app.plugins.command("set_bus_system").unwrap().clone();
    let args = json!({ "name": "X" }).as_object().cloned().unwrap();
    app.session.run_command(&app.plugins, &command, Origin::Editor, &args).unwrap();
    app.session.commit(true);
    let after = app.session.prj.plc.clone();
    assert_eq!(after.stations[0].comment, "typed");
    assert!(after.network("X").is_some());
    app.session.undo();
    app.session.commit(true);
    app.session.redo();
    assert_eq!(app.session.prj.plc, after);
    while app.session.prj.plc != configured {
        app.session.undo();
        assert!(app.session.prj.plc.stations.len() == 1, "undo stays inside the PLC steps");
    }
}

#[test]
fn undo_drops_the_open_edit() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.replace_project(openecraft_core::sample::demo_project(), None);
    let start = app.session.prj.plc.clone();
    app.plc_action(&ctx, Action::Auto);
    let mut hw = app.session.prj.plc.clone();
    hw.stations[0].comment = "typed".into();
    app.plc_open_edit(hw);
    app.session.undo();
    assert!(!app.session.has_open_ops());
    app.session.commit(true);
    assert_eq!(app.session.prj.plc, start);
}
