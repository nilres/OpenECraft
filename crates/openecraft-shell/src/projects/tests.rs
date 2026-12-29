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
    let carried = next.take_projects();
    let mut side = crate::dock::Side { windows: next, ..Default::default() };
    crate::dock::reset(Workspace::Schematic, &mut main, &mut side);
    side.windows.adopt(carried);
    assert_eq!(side.windows.list.len(), 1);
    assert_eq!(side.windows.list[0].project(), Some(a));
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
    // Its own window, a window of panes that follow the project in front, or no window:
    // it stays.
    assert_eq!(projects.drop_target(&windows, &rects, Some(win), at(1200.0, 300.0)), PageDrop::Here);
    assert_eq!(projects.drop_target(&windows, &rects, None, at(200.0, 850.0)), PageDrop::Here);
    assert_eq!(projects.drop_target(&windows, &rects, Some(win), at(200.0, 850.0)), PageDrop::Here);
    assert_eq!(projects.drop_target(&windows, &rects, None, at(2000.0, 2000.0)), PageDrop::Here);
}

#[test]
fn a_window_of_panes_that_shows_the_main_projects_page_takes_the_page_into_the_main_project() {
    let (projects, mut windows, mut main, a) = two_projects();
    let win = windows.of_project(a).unwrap();
    let page = windows.open(&mut main, Pane::Page).unwrap();
    let r = |x: f32, y: f32, w: f32, h: f32| egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(w, h));
    let rects = [(None, r(0.0, 0.0, 1000.0, 800.0)), (Some(win), r(1100.0, 0.0, 600.0, 500.0)), (Some(page), r(2000.0, 0.0, 800.0, 600.0))];
    // From A's window onto the main project's page in a window of its own.
    assert_eq!(projects.drop_target(&windows, &rects, Some(win), egui::pos2(2400.0, 300.0)), PageDrop::Into(MAIN));
    // From the main window: into its own project, which the editor takes as no copy.
    assert_eq!(projects.drop_target(&windows, &rects, None, egui::pos2(2400.0, 300.0)), PageDrop::Into(MAIN));
}

#[test]
fn a_window_that_never_had_the_focus_lies_below_the_window_the_drag_comes_from() {
    let (mut projects, mut windows, mut main, a) = two_projects();
    let win = windows.of_project(a).unwrap();
    let r = |x: f32, y: f32, w: f32, h: f32| egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(w, h));
    let rects = [(None, r(0.0, 0.0, 1000.0, 800.0)), (Some(win), r(500.0, 100.0, 600.0, 500.0))];
    let both = egui::pos2(700.0, 300.0);
    // Nothing had the focus yet: which window is on top is not known.
    assert_eq!(projects.drop_target(&windows, &rects, None, both), PageDrop::Unclear);
    // The main window had the focus (the drag starts there), A's window behind it never:
    // the page stays, so that it can be moved in its own list.
    projects.raise(None);
    assert_eq!(projects.drop_target(&windows, &rects, None, both), PageDrop::Here);
    // A window of panes that follows the project in front, behind the maximised main
    // window, never had the focus: a drag in the main window stays there.
    let tools = windows.open(&mut main, Pane::LayoutView).unwrap();
    let rects = [(None, r(0.0, 0.0, 1000.0, 800.0)), (Some(tools), r(0.0, 0.0, 600.0, 500.0))];
    assert_eq!(projects.drop_target(&windows, &rects, None, egui::pos2(100.0, 100.0)), PageDrop::Here);
}

#[test]
fn windows_under_the_pointer_that_take_the_page_alike_make_no_overlap_unclear() {
    let (mut projects, mut windows, mut main, a) = two_projects();
    let win = windows.of_project(a).unwrap();
    let tools = windows.open(&mut main, Pane::LayoutView).unwrap();
    let r = |x: f32, y: f32, w: f32, h: f32| egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(w, h));
    let rects = [(None, r(0.0, 0.0, 1000.0, 800.0)), (Some(win), r(1100.0, 0.0, 600.0, 500.0)), (Some(tools), r(1200.0, 100.0, 300.0, 300.0))];
    projects.raise(None);
    // From the main window over A's window and a window of panes, neither focused: one
    // would copy into A, the other not, so it is not known.
    assert_eq!(projects.drop_target(&windows, &rects, None, egui::pos2(1300.0, 200.0)), PageDrop::Unclear);
    // From A's window, which never had the focus here, over its own window and the window
    // of panes: it stays either way.
    assert_eq!(projects.drop_target(&windows, &rects, Some(win), egui::pos2(1300.0, 200.0)), PageDrop::Here);
}

#[test]
fn the_stacking_order_forgets_closed_and_renumbered_windows() {
    let (mut projects, mut windows, mut main, a) = two_projects();
    let win = windows.of_project(a).unwrap();
    let tools = windows.open(&mut main, Pane::LayoutView).unwrap();
    projects.raise(Some(win));
    projects.raise(Some(tools));
    projects.raise(None);
    windows.close(&mut main, tools);
    projects.keep_raised(&windows);
    assert_eq!(projects.raised, [Some(win), None]);
    projects.forget_raised();
    assert!(projects.raised.is_empty());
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
    // Windows: the main window on a screen at 150 %, pixels 0..2560; A's window on one at
    // 100 %, pixels 2560..4480. Egui gives each rectangle in the points of its own window.
    let (hi, lo) = (Projects::screen_scale(1.5, false), Projects::screen_scale(1.0, false));
    assert_eq!(hi, 1.5, "a point covers the screen's pixels per point");
    let main = Projects::on_screen(egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(2560.0 / 1.5, 1440.0 / 1.5)), hi, 1.0);
    let other = Projects::on_screen(egui::Rect::from_min_max(egui::pos2(2560.0, 0.0), egui::pos2(4480.0, 1080.0)), lo, 1.0);
    let rects = [(None, main), (Some(win), other)];
    // Released at pixel x 3000: 2000 in the points of the main window.
    let at = Projects::on_screen(egui::Rect::from_min_size(egui::pos2(2000.0, 200.0), egui::Vec2::ZERO), hi, 1.0).min;
    assert_eq!(at.x, 3000.0);
    assert_eq!(projects.drop_target(&windows, &rects, None, at), PageDrop::Into(a));
    // In points of the main window the point would miss A's window.
    assert_eq!(projects.drop_target(&windows, &rects, None, egui::pos2(2000.0, 200.0)), PageDrop::Here);
}

#[test]
fn on_macos_windows_on_screens_of_different_scales_are_compared_in_points() {
    let (mut projects, windows, _main, a) = two_projects();
    let win = windows.of_project(a).unwrap();
    projects.raise(None);
    // A Retina screen (2 pixels per point) at points 0..1512 and a screen of 1 pixel per
    // point right of it; macOS gives both windows' rectangles in these points, so a point
    // of either covers one there.
    let (retina, plain) = (Projects::screen_scale(2.0, true), Projects::screen_scale(1.0, true));
    assert_eq!(retina, 1.0);
    let main = Projects::on_screen(egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1512.0, 982.0)), retina, 1.0);
    let other = Projects::on_screen(egui::Rect::from_min_max(egui::pos2(1600.0, 0.0), egui::pos2(2800.0, 900.0)), plain, 1.0);
    let rects = [(None, main), (Some(win), other)];
    let at = Projects::on_screen(egui::Rect::from_min_size(egui::pos2(2000.0, 200.0), egui::Vec2::ZERO), retina, 1.0).min;
    assert_eq!(projects.drop_target(&windows, &rects, None, at), PageDrop::Into(a));
    // Times the Retina screen's scale the point would miss A's window.
    let doubled = Projects::on_screen(egui::Rect::from_min_size(egui::pos2(2000.0, 200.0), egui::Vec2::ZERO), 2.0, 1.0).min;
    assert_eq!(projects.drop_target(&windows, &rects, None, doubled), PageDrop::Here);
}

#[test]
fn the_replay_conflicts_keep_the_project_they_were_opened_for() {
    let (mut projects, mut windows, mut main, a) = two_projects();
    let conflicts = Pane::Tool(ToolPane::ReplayConflicts);
    projects.focus(&windows, windows.of_project(a));
    assert_eq!(projects.shown(&windows, conflicts), a, "opened for none: the one in front");
    projects.open_for(conflicts, a);
    projects.open_for(Pane::Tool(ToolPane::Reports), MAIN);
    projects.focus(&windows, None);
    assert_eq!(projects.shown(&windows, conflicts), a);
    assert_eq!(projects.shown(&windows, Pane::Tool(ToolPane::Reports)), MAIN, "the others follow the front");
    // Also in the window of another project.
    let b = projects.add();
    windows.open(&mut main, Pane::Project(b)).unwrap();
    windows.move_to(&mut main, conflicts, windows.of_project(b).unwrap());
    assert_eq!(projects.shown(&windows, conflicts), a);
    projects.close(a);
    assert_ne!(projects.shown(&windows, conflicts), a);
    projects.open_for(conflicts, MAIN);
    projects.focus(&windows, windows.of_project(b));
    assert_eq!(projects.shown(&windows, conflicts), MAIN);
    projects.replaced(MAIN);
    assert_eq!(projects.shown(&windows, conflicts), b);
}
