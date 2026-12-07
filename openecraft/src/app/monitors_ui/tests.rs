use super::*;
// uses of the module
use crate::monitors::Monitor;
use crate::pane_windows::{Geometry, WindowPlace};
use crate::dock::LeftTab;

fn app() -> App {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx));
    app.own_windows = true;
    app.set_workspace(Workspace::Panel);
    app
}

#[test]
fn a_monitor_restore_applies_the_windows_only() {
    let mut app = app();
    let mut layout = app.current_layout("setup");
    layout.workspace = Workspace::Schematic.key().to_string();
    layout.left_tab = LeftTab::Devices.key().to_string();
    layout.ribbon = crate::ribbon::Custom { hidden: vec!["home/clipboard".into()], ..Default::default() }.to_json();
    let (workspace, tab) = (app.workspace, crate::dock::active_tab(&app.dock));
    let monitors = [Monitor { x: 0, y: 0, w: 1920, h: 1080 }];
    layout.main_window = Some(WindowPlace { geometry: Some(Geometry::of([10.0, 20.0], [800.0, 600.0], 1.0)), maximized: false, fullscreen: false });
    let commands = app.restore_setup(&layout, &monitors, 1.0);
    assert!(!commands.is_empty(), "the main window comes back");
    assert_eq!(app.workspace, workspace, "the workspace stays");
    assert_eq!(crate::dock::active_tab(&app.dock), tab, "the navigator tab stays");
    assert!(app.ribbon.custom == crate::ribbon::Custom::default(), "the ribbon stays");
}

#[test]
fn a_monitor_restore_keeps_the_arrangement_of_another_workspace_for_that_workspace() {
    let mut app = app();
    app.set_workspace(Workspace::Schematic);
    let schematic = app.current_layout("two monitors");
    app.set_workspace(Workspace::Panel);
    // The tiles are a map: compared as JSON values, not as text.
    let tree = |t: &str| serde_json::from_str::<serde_json::Value>(t).unwrap();
    let panel = tree(&crate::dock::to_json(&app.dock));
    app.restore_setup(&schematic, &[Monitor { x: 0, y: 0, w: 1920, h: 1080 }], 1.0);
    assert_eq!(app.workspace, Workspace::Panel);
    assert_eq!(tree(&crate::dock::to_json(&app.dock)), panel, "the panel layout keeps its own panes");
    app.set_workspace(Workspace::Schematic);
    assert_eq!(tree(&crate::dock::to_json(&app.dock)), tree(&schematic.dock), "the schematic arrangement comes back in its workspace");
}

#[test]
fn a_monitor_restore_puts_project_windows_back_where_they_were() {
    let mut app = app();
    let mut prj = Project::new_default();
    prj.info.name = "Second".into();
    app.open_project_window(prj, None);
    let n = *app.projects.ids().last().unwrap();
    let place = WindowPlace { geometry: Some(Geometry::of([2000.0, 40.0], [1200.0, 800.0], 1.0)), maximized: true, fullscreen: false };
    let mut layout = app.current_layout("setup");
    layout.project_windows = vec![(n, place)];
    app.restore_setup(&layout, &[Monitor { x: 0, y: 0, w: 3840, h: 1080 }], 1.0);
    assert!(app.shell.windows.of_project(n).is_some(), "the window stays open");
    assert_eq!(app.shell.windows.project_places(), vec![(n, place)]);
}
