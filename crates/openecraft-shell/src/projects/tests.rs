use super::*;
use crate::dock::{default_tree_for, LeftTab, ToolPane};
use crate::workspaces::Workspace;

/// A main window and one more project in a window of its own.
fn two_projects() -> (Projects, PaneWindows, egui_tiles::Tree<Pane>, u32) {
    let mut main = default_tree_for(Workspace::Schematic);
    let mut windows = PaneWindows::default();
    let mut projects = Projects::default();
    let a = projects.add();
    windows.open(&mut main, Pane::Project(a)).unwrap();
    (projects, windows, main, a)
}

#[test]
fn a_project_opens_in_a_window_that_names_it() {
    let (projects, windows, main, a) = two_projects();
    assert_eq!(projects.ids(), [MAIN, a]);
    let id = windows.of_project(a).expect("a window");
    assert_eq!(windows.get(id).unwrap().project(), Some(a));
    // The page stays in the main window.
    assert!(crate::dock::find(&main, Pane::Page).is_some());
    assert_eq!(projects.shown(&windows, Pane::Project(a)), a);
    assert_eq!(projects.shown(&windows, Pane::Page), MAIN);
}

#[test]
fn panes_follow_the_window_in_front() {
    let (mut projects, mut windows, mut main, a) = two_projects();
    let nav = Pane::Navigator(LeftTab::Devices);
    assert_eq!(projects.shown(&windows, nav), MAIN);
    let win = windows.of_project(a).unwrap();
    projects.focus(&windows, Some(win));
    assert_eq!(projects.front, a);
    assert_eq!(projects.shown(&windows, nav), a, "the navigator of the main window shows the front project");
    assert_eq!(projects.shown(&windows, Pane::Page), MAIN, "the page of the main window keeps its own");
    // A pane moved into the window of the project belongs to it, whoever is in front.
    assert!(windows.move_to(&mut main, Pane::Tool(ToolPane::Reports), win));
    projects.focus(&windows, None);
    assert_eq!(projects.front, MAIN);
    assert_eq!(projects.shown(&windows, Pane::Tool(ToolPane::Reports)), a);
    assert_eq!(projects.shown(&windows, nav), MAIN);
}

#[test]
fn a_window_without_a_project_leaves_the_front() {
    let (mut projects, mut windows, mut main, a) = two_projects();
    projects.focus(&windows, windows.of_project(a));
    let other = windows.open(&mut main, Pane::LayoutView).unwrap();
    projects.focus(&windows, Some(other));
    assert_eq!(projects.front, a);
    projects.focus(&windows, Some(99));
    assert_eq!(projects.front, a, "an unknown window changes nothing");
}

#[test]
fn closing_the_window_closes_the_project() {
    let (mut projects, mut windows, mut main, a) = two_projects();
    let b = projects.add();
    windows.open(&mut main, Pane::Project(b)).unwrap();
    assert_eq!((a, b), (1, 2));
    projects.focus(&windows, windows.of_project(b));
    let win = windows.of_project(b).unwrap();
    windows.close(&mut main, win);
    assert!(crate::dock::find(&main, Pane::Project(b)).is_none(), "a project does not dock in the main window");
    assert_eq!(projects.orphans(&windows), [b]);
    projects.close(b);
    assert_eq!(projects.ids(), [MAIN, a]);
    assert_eq!(projects.front, MAIN);
    // The main project cannot be closed.
    projects.close(MAIN);
    assert_eq!(projects.ids(), [MAIN, a]);
}

#[test]
fn windows_of_projects_stay_when_the_workspace_changes_and_do_not_come_back_at_start() {
    let (_, mut windows, mut main, a) = two_projects();
    windows.open(&mut main, Pane::LayoutView).unwrap();
    let carried = windows.take_projects();
    assert_eq!(windows.list.len(), 1);
    let mut next = PaneWindows::default();
    next.open(&mut main, Pane::Tool(ToolPane::Reports)).unwrap();
    next.adopt(carried);
    assert_eq!(next.list.len(), 2);
    assert!(next.of_project(a).is_some());
    let ids = next.ids();
    assert_ne!(ids[0], ids[1]);
    // Saved with the windows, a project is not restored.
    let restored = PaneWindows::from_json(&next.to_json(), &main);
    assert!(restored.of_project(a).is_none());
    assert_eq!(restored.list.len(), 1);
    // Reset pane layout closes the windows of panes only.
    next.close_all(&mut main);
    assert_eq!(next.list.len(), 1);
    assert_eq!(next.list[0].project(), Some(a));
}

#[test]
fn the_project_server_and_the_vault_show_the_main_project() {
    let (mut projects, windows, _main, a) = two_projects();
    projects.focus(&windows, windows.of_project(a));
    assert_eq!(projects.shown(&windows, Pane::Tool(ToolPane::Reports)), a);
    assert_eq!(projects.shown(&windows, Pane::Tool(ToolPane::ProjectServer)), MAIN, "they save and check in the main project");
    assert_eq!(projects.shown(&windows, Pane::Tool(ToolPane::Vault)), MAIN);
}

#[test]
fn a_page_dragged_out_of_a_window_drops_into_the_project_of_the_window_under_it() {
    let (projects, mut windows, mut main, a) = two_projects();
    let win = windows.of_project(a).unwrap();
    let tools = windows.open(&mut main, Pane::LayoutView).unwrap();
    let r = |x: f32, y: f32, w: f32, h: f32| egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(w, h));
    let rects = [(None, r(0.0, 0.0, 1000.0, 800.0)), (Some(win), r(900.0, 100.0, 600.0, 500.0)), (Some(tools), r(100.0, 600.0, 300.0, 300.0))];
    let at = |x: f32, y: f32| egui::pos2(x, y);
    // Out of the main window onto the project's window.
    assert_eq!(projects.drop_target(&windows, &rects, None, at(1200.0, 300.0)), PageDrop::Into(a));
    // Out of the project's window onto the main window.
    assert_eq!(projects.drop_target(&windows, &rects, Some(win), at(500.0, 300.0)), PageDrop::Into(MAIN));
    // Its own window, a window of panes without a project, or no window: it stays.
    assert_eq!(projects.drop_target(&windows, &rects, Some(win), at(1200.0, 300.0)), PageDrop::Here);
    assert_eq!(projects.drop_target(&windows, &rects, None, at(200.0, 850.0)), PageDrop::Here);
    assert_eq!(projects.drop_target(&windows, &rects, None, at(2000.0, 2000.0)), PageDrop::Here);
}

#[test]
fn where_windows_overlap_the_one_focused_last_takes_the_page_and_without_it_nothing_does() {
    let (mut projects, mut windows, mut main, a) = two_projects();
    let b = projects.add();
    windows.open(&mut main, Pane::Project(b)).unwrap();
    let (wa, wb) = (windows.of_project(a).unwrap(), windows.of_project(b).unwrap());
    let r = |x: f32, y: f32, w: f32, h: f32| egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(w, h));
    let rects = [(None, r(0.0, 0.0, 1000.0, 800.0)), (Some(wa), r(100.0, 100.0, 400.0, 400.0)), (Some(wb), r(300.0, 300.0, 400.0, 400.0))];
    let both = egui::pos2(400.0, 400.0);
    // Which of A and B lies on top is not known: the page goes nowhere.
    assert_eq!(projects.drop_target(&windows, &rects, None, both), PageDrop::Unclear);
    projects.raise(Some(wb));
    projects.raise(Some(wa));
    projects.raise(None);
    // The main window was raised last (the drag started there): over A and B it stays.
    assert_eq!(projects.drop_target(&windows, &rects, None, both), PageDrop::Here);
    // From B's window, where A lies over B: into A, not into the main window under both.
    projects.raise(Some(wb));
    assert_eq!(projects.drop_target(&windows, &rects, Some(wb), both), PageDrop::Here, "B was raised last");
    projects.raise(Some(wa));
    assert_eq!(projects.drop_target(&windows, &rects, Some(wb), both), PageDrop::Into(a));
    // Over the main window alone, from B.
    assert_eq!(projects.drop_target(&windows, &rects, Some(wb), egui::pos2(900.0, 100.0)), PageDrop::Into(MAIN));
}

#[test]
fn windows_on_screens_of_different_scales_are_compared_in_pixels() {
    let (mut projects, windows, _main, a) = two_projects();
    let win = windows.of_project(a).unwrap();
    projects.raise(None);
    // The main window on a screen at 150 %, pixels 0..2560; A's window on one at 100 %,
    // pixels 2560..4480. Egui gives each rectangle in the points of its own window.
    let main = Projects::in_pixels(egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(2560.0 / 1.5, 1440.0 / 1.5)), 1.5, 1.0);
    let other = Projects::in_pixels(egui::Rect::from_min_max(egui::pos2(2560.0, 0.0), egui::pos2(4480.0, 1080.0)), 1.0, 1.0);
    let rects = [(None, main), (Some(win), other)];
    // Released at pixel x 3000: 2000 in the points of the main window.
    let at = Projects::in_pixels(egui::Rect::from_min_size(egui::pos2(2000.0, 200.0), egui::Vec2::ZERO), 1.5, 1.0).min;
    assert_eq!(at.x, 3000.0);
    assert_eq!(projects.drop_target(&windows, &rects, None, at), PageDrop::Into(a));
    // In points of the main window the point would miss A's window.
    assert_eq!(projects.drop_target(&windows, &rects, None, egui::pos2(2000.0, 200.0)), PageDrop::Here);
}
