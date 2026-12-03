use super::*;

/// The editor with the self-holding relay open and analysed.
fn app() -> (App, egui::Context) {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.replace_project(openecraft_core::sample::example("self_holding_relay").expect("example"), None);
    app.session.refresh(&app.plugins, false);
    while app.session.opening().is_some() {
        app.session.opening_shown();
        app.session.refresh(&app.plugins, false);
    }
    (app, ctx)
}

fn symbol_at(app: &App, tag: &str) -> (usize, openecraft_core::geom::P) {
    let page = app.session.page;
    let s = app.session.prj.pages[page].symbols.iter().find(|s| s.tag.ends_with(tag)).expect("symbol");
    (page, s.pos)
}

fn on(app: &App, tag: &str) -> bool {
    app.simulation.sim.devices().into_iter().find(|d| d.tag.ends_with(tag)).expect("device").on
}

#[test]
fn the_simulation_starts_with_its_workspace_and_ends_when_it_is_left() {
    let (mut app, ctx) = app();
    assert_eq!(app.cmd_checked(Cmd::SimulationRun), Some(false));
    assert!(!app.cmd_enabled(Cmd::SimulationPause) && !app.cmd_enabled(Cmd::SimulationStep));
    app.run(&ctx, Cmd::SimulationRun);
    assert_eq!(app.workspace, Workspace::Simulation);
    assert!(app.simulation.sim.running());
    assert_eq!(app.cmd_checked(Cmd::SimulationRun), Some(true));
    assert_eq!(app.cmd_checked(Cmd::WorkspaceSimulation), Some(true));
    assert_eq!(app.ribbon.tab, crate::ribbon::TabId::Simulation);
    // The page cannot be edited while the simulation runs.
    assert!(!app.page_editable() && !app.cmd_enabled(Cmd::WireTool));
    app.run(&ctx, Cmd::SimulationRun);
    assert!(!app.simulation.sim.running() && app.page_editable());
    assert_eq!(app.workspace, Workspace::Simulation, "stopped to change the circuit and run again");
    app.run(&ctx, Cmd::SimulationRun);
    app.run(&ctx, Cmd::WorkspaceSchematic);
    assert!(!app.simulation.sim.running());
    app.run(&ctx, Cmd::WorkspaceSimulation);
    assert!(app.simulation.sim.running());
}

#[test]
fn a_click_on_the_page_operates_the_device_there() {
    let (mut app, ctx) = app();
    app.run(&ctx, Cmd::SimulationRun);
    let (page, start) = symbol_at(&app, "-S2");
    app.simulation_click(&ctx, page, start);
    app.simulation.sim.tick(0.1);
    assert!(on(&app, "-S2") && on(&app, "-K1"));
    app.simulation.sim.tick(0.5);
    assert!(!on(&app, "-S2") && on(&app, "-K1"), "released, the relay holds itself");
    // The coil of the relay is not operated by hand; a click beside everything does nothing.
    let (_, relay) = symbol_at(&app, "-K1");
    app.simulation_click(&ctx, page, relay);
    app.simulation_click(&ctx, page, openecraft_core::geom::p(-500.0, -500.0));
    app.simulation.sim.tick(0.5);
    assert!(on(&app, "-K1"));
    assert!(app.editor.selection.is_empty());
}

#[test]
fn pause_step_reset_and_speed_act_on_the_running_simulation() {
    let (mut app, ctx) = app();
    app.run(&ctx, Cmd::SimulationRun);
    let time = |app: &App| app.simulation.sim.run().expect("running").time();
    app.run(&ctx, Cmd::SimulationPause);
    assert_eq!(app.cmd_checked(Cmd::SimulationPause), Some(true));
    app.simulation.sim.tick(1.0);
    assert_eq!(time(&app), 0.0);
    app.run(&ctx, Cmd::SimulationStep);
    assert!(time(&app) > 0.0);
    let (page, start) = symbol_at(&app, "-S2");
    app.simulation_click(&ctx, page, start);
    assert!(on(&app, "-S2"));
    app.run(&ctx, Cmd::SimulationReset);
    assert!(!on(&app, "-S2") && time(&app) == 0.0);
    assert!(app.simulation.sim.paused, "a reset keeps the pause");
    app.run(&ctx, Cmd::SimulationPause);
    assert!(!app.simulation.sim.paused);
}

#[test]
fn the_page_is_drawn_live_and_the_pane_lists_devices_and_scenarios() {
    let (mut app, ctx) = app();
    let steps = scenario::parse("press -S2; wait 0.2; release -S2; wait 0.5; expect -K1 on").expect("steps");
    app.session.prj.simulation.scenarios.push(openecraft_core::model::simulation::Scenario { name: "Start".into(), steps, ..Default::default() });
    app.run(&ctx, Cmd::SimulationRun);
    app.simulation_play("Start");
    assert!(on(&app, "-K1") && app.simulation.sim.paused);
    let page = app.session.page;
    app.simulation_on_page(page);
    assert!(app.editor.read_only && app.editor.live.as_ref().is_some_and(|l| !l.wires.is_empty() && !l.paths.is_empty()));
    let mut texts = Vec::new();
    let mut out = ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(500.0, 900.0))), ..Default::default() }, |ui| {
        app.simulation_pane(ui);
    });
    out.textures_delta.clear();
    for s in &out.shapes {
        if let egui::Shape::Text(t) = &s.shape {
            texts.push(t.galley.text().to_string());
        }
    }
    for expected in ["Start", "expect -K1 on", "Passed", "Scenarios"] {
        assert!(texts.iter().any(|t| t.contains(expected)), "{expected}: {texts:?}");
    }
    assert!(texts.iter().any(|t| t.ends_with("-K1")), "{texts:?}");
    app.simulation.sim.stop();
    app.simulation_on_page(page);
    assert!(app.editor.live.is_none());
}

#[test]
fn a_project_just_opened_is_simulated_as_soon_as_its_analysis_is_there() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.replace_project(openecraft_core::sample::example("self_holding_relay").expect("example"), None);
    app.session.refresh(&app.plugins, false);
    assert!(app.session.opening().is_some(), "the analysis is built in the background");
    app.run(&ctx, Cmd::SimulationRun);
    app.simulation_frame(&ctx);
    assert!(!app.simulation.sim.running() && app.cmd_checked(Cmd::SimulationRun) == Some(true), "started, waiting for the circuit");
    while app.session.opening().is_some() {
        app.session.opening_shown();
        app.session.refresh(&app.plugins, false);
    }
    app.simulation_frame(&ctx);
    assert!(app.simulation.sim.running());
    assert!(on(&app, "-P2"), "the circuit is the one of the project");
}
