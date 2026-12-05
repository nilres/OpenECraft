use super::*;

fn app() -> (App, egui::Context) {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.own_windows = true;
    app.set_workspace(Workspace::Panel);
    app.session.prj.legacy_mut().info.name = "First".into();
    (app, ctx)
}

fn second(app: &mut App, name: &str) -> u32 {
    let mut prj = Project::new_default();
    prj.info.name = name.into();
    app.open_project_window(prj, None);
    *app.projects.ids().last().unwrap()
}

/// A frame with the windows of panes (embedded: the test has no window system).
fn frame(app: &mut App, ctx: &egui::Context) {
    ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400., 900.))), ..Default::default() }, |ui| {
        app.follow_front_window(ui.ctx());
        let idx = std::mem::take(&mut app.session.index);
        app.pane_windows(ui.ctx(), &idx);
        app.session.index = idx;
    })
    .drop_without_applying_deltas();
}

#[test]
fn two_projects_open_side_by_side_and_each_window_names_its_project() {
    let (mut app, ctx) = app();
    assert!(app.cmd_enabled(Cmd::OpenInNewWindow) && app.cmd_enabled(Cmd::NewInNewWindow));
    app.run(&ctx, Cmd::NewInNewWindow);
    assert_eq!(app.projects.ids().len(), 2);
    let n = app.projects.ids()[1];
    let window = app.shell.windows.of_project(n).expect("a window of its own");
    assert!(app.pane_window_title(window).contains(&app.project_label(n)));
    assert!(app.pane_window_title(window).ends_with("OpenECraft"));
    // The main window keeps the first project.
    assert_eq!(app.project_label(MAIN), "First");
    assert_eq!(app.session.prj.info.name, "First");
    assert!(crate::dock::find(&app.dock, Pane::Page).is_some());
    frame(&mut app, &ctx);
    frame(&mut app, &ctx);
    assert_eq!(app.current, MAIN, "the project in front is back in place after the frame");
    assert_eq!(app.session.prj.info.name, "First");
}

#[test]
fn panes_show_the_project_of_the_window_in_front() {
    let (mut app, _ctx) = app();
    let n = second(&mut app, "Second");
    let window = app.shell.windows.of_project(n).unwrap();
    let nav = Pane::Navigator(crate::dock::LeftTab::Devices);
    assert_eq!(app.projects.shown(&app.shell.windows, nav), MAIN);
    app.projects.focus(&app.shell.windows, Some(window));
    app.activate(app.projects.front);
    assert_eq!(app.session.prj.info.name, "Second", "the commands and the panes act on it");
    assert_eq!(app.projects.shown(&app.shell.windows, nav), n);
    assert_eq!(app.project_label(MAIN), "First", "the other project is parked, not lost");
    // An edit goes to the project in front only.
    app.session.prj.legacy_mut().info.name = "Second B".into();
    app.projects.focus(&app.shell.windows, None);
    app.activate(app.projects.front);
    assert_eq!(app.session.prj.info.name, "First");
    assert_eq!(app.project_label(n), "Second B");
}

#[test]
fn closing_a_window_closes_its_project_unless_it_has_unsaved_changes() {
    let (mut app, ctx) = app();
    let a = second(&mut app, "A");
    let b = second(&mut app, "B");
    app.parked.iter_mut().find(|p| p.project == b).unwrap().session.mark_unsaved();
    app.shell.windows.remove(Pane::Project(a));
    app.shell.windows.remove(Pane::Project(b));
    frame(&mut app, &ctx);
    assert_eq!(app.projects.ids(), [MAIN, b], "A closed, B stays");
    assert!(app.shell.windows.of_project(b).is_some(), "its window came back");
    assert!(app.messages.last().is_some_and(|m| m.text.contains('B')));
    assert_eq!(app.parked.len(), 1);
}

#[test]
fn the_window_in_front_can_be_a_project_that_is_swapped_in_for_the_frame() {
    let (mut app, ctx) = app();
    let n = second(&mut app, "Second");
    app.projects.front = n;
    frame(&mut app, &ctx);
    assert_eq!(app.current, n);
    assert_eq!(app.session.prj.info.name, "Second");
    // Saving keeps the project of the main window for the next start.
    app.activate(MAIN);
    assert_eq!(app.session.prj.info.name, "First");
}

#[test]
fn windows_of_projects_follow_the_workspace_changes() {
    let (mut app, _ctx) = app();
    let n = second(&mut app, "Second");
    app.set_workspace(Workspace::Schematic);
    assert!(app.shell.windows.of_project(n).is_some());
    app.reset_layout();
    assert!(app.shell.windows.of_project(n).is_some());
}

#[test]
fn applying_a_saved_workspace_keeps_the_windows_of_projects() {
    let (mut app, _ctx) = app();
    let n = second(&mut app, "Second");
    let layout = app.current_layout("saved");
    app.apply_layout(&layout);
    assert!(app.shell.windows.of_project(n).is_some());
}

#[test]
fn closing_asks_for_every_project_with_unsaved_changes() {
    let (mut app, _ctx) = app();
    let n = second(&mut app, "Second");
    assert!(app.unsaved_projects(true).is_empty());
    let p = app.parked.iter_mut().find(|p| p.project == n).unwrap();
    p.session.prj.legacy_mut().info.name = "Changed".into();
    p.session.commit(true);
    // The front project is clean, a parked one is not: only closing cares.
    assert_eq!(app.unsaved_projects(true), vec![n]);
    assert!(app.unsaved_projects(false).is_empty());
}
