use openecraft_core::plc_hw::HardwareExt;
use super::*;
// uses of the module
use openecraft_i18n::tr;
use super::super::App;
use openecraft_core::engine::Origin;
use openecraft_core::plc_hw::{PortRef, Scheme};
use serde_json::json;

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

fn configured() -> (egui::Context, App) {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.replace_project(openecraft_core::sample::demo_project(), None);
    app.plc_action(&ctx, Action::Auto);
    (ctx, app)
}

#[test]
fn stations_named_with_a_colon_connect() {
    let (ctx, mut app) = configured();
    app.plc_step("set_station", |hw, cards| hw.rename_station(cards, "PLC1", "S7:main"));
    app.plc_action(&ctx, Action::AddStation);
    app.plc_ui.new_a = PortRef::new("S7:main", "X1 P1");
    app.plc_ui.new_b = PortRef::new("PLC1", "X1 P1");
    app.plc_action(&ctx, Action::Connect);
    assert_eq!(app.session.prj.plc.connections.len(), 1);
    assert_eq!(app.session.prj.plc.connections[0].a, PortRef::new("S7:main", "X1 P1"));
    assert!(app.session.prj.plc_cards.values().all(|c| c.station == "S7:main"), "the cards moved with the rename");
}

#[test]
fn the_scheme_of_a_station_named_with_spaces_changes_that_station() {
    let (ctx, mut app) = configured();
    app.plc_step("set_station", |hw, cards| hw.rename_station(cards, "PLC1", "PLC_1 "));
    app.plc_action(&ctx, Action::Scheme(0, Scheme::Iec));
    let stations = &app.session.prj.plc.stations;
    assert_eq!(stations.len(), 1, "no new station");
    assert_eq!((stations[0].name.as_str(), stations[0].scheme), ("PLC_1 ", Scheme::Iec));
    app.plc_action(&ctx, Action::Rename("PLC_1 ".into(), "PLC_1".into()));
    assert_eq!(app.session.prj.plc.stations[0].name, "PLC_1");
    let networks = app.session.prj.plc.networks.len();
    app.plc_action(&ctx, Action::AddNetwork);
    app.plc_step("set_bus_system", |hw, _| hw.networks.last_mut().unwrap().name = "BUS 1 ".into());
    app.plc_action(&ctx, Action::RemoveNetwork("BUS 1 ".into()));
    assert_eq!(app.session.prj.plc.networks.len(), networks);
    assert!(app.session.prj.plc.network("BUS 1 ").is_none());
}

#[test]
fn the_pane_edits_the_hardware_with_the_plugin_switched_off() {
    let (ctx, mut app) = configured();
    let networks = app.session.prj.plc.networks.len();
    app.plugins.set_enabled("plc", false);
    app.plc_action(&ctx, Action::AddStation);
    app.plc_action(&ctx, Action::AddNetwork);
    app.plc_ui.new_a = PortRef::new("PLC1", "X1 P1");
    app.plc_ui.new_b = PortRef::new("PLC2", "X1 P1");
    app.plc_action(&ctx, Action::Connect);
    app.plc_action(&ctx, Action::Rename("PLC2".into(), "ET1".into()));
    let hw = app.session.prj.plc.clone();
    assert_eq!((hw.stations.len(), hw.networks.len(), hw.connections.len()), (2, networks + 1, 1));
    assert_eq!(hw.connections[0].b.station, "ET1");
    // What changes more than the hardware needs the plugin: the pane says so.
    app.plc_action(&ctx, Action::Scheme(0, Scheme::Iec));
    assert_eq!(app.session.prj.plc, hw);
    assert_eq!(app.messages.last().unwrap().text, tr("The PLC plugin is switched off"));
    app.plc_action(&ctx, Action::RemoveStation("ET1".into()));
    assert!(app.session.prj.plc.connections.is_empty());
    app.session.undo();
    assert_eq!(app.session.prj.plc, hw);
}
