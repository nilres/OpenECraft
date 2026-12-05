use super::*;
use crate::dock::{default_tree_for, LeftTab, ToolPane};
use crate::workspaces::Workspace;

/// Every pane is in one place: the main tree or one window.
fn assert_once(main: &Tree<Pane>, w: &PaneWindows) {
    let all: Vec<Pane> = dock::panes(main).into_iter().chain(w.panes()).collect();
    for p in &all {
        assert_eq!(all.iter().filter(|q| *q == p).count(), 1, "{p:?} twice");
    }
}

#[test]
fn a_pane_opens_in_a_window_of_its_own_and_leaves_the_main_window() {
    let mut main = default_tree_for(Workspace::Panel);
    let mut w = PaneWindows::default();
    let id = w.open(&mut main, Pane::LayoutView).unwrap();
    assert_eq!(id, 2, "the main window is window 1");
    assert_eq!(w.find(Pane::LayoutView), Some(id));
    assert!(dock::find(&main, Pane::LayoutView).is_none());
    assert_once(&main, &w);
    // Again: it has its window already.
    assert_eq!(w.open(&mut main, Pane::LayoutView), Some(id));
    assert_eq!(w.list.len(), 1);
    // A closed pane opens in a window too.
    let id3 = w.open(&mut main, Pane::Tool(ToolPane::Reports)).unwrap();
    assert_eq!(id3, 3);
    assert_once(&main, &w);
}

#[test]
fn the_page_and_the_last_document_stay_in_the_main_window() {
    let mut main = default_tree_for(Workspace::Schematic);
    let mut w = PaneWindows::default();
    assert_eq!(w.open(&mut main, Pane::Page), None);
    assert!(dock::find(&main, Pane::Page).is_some());
    let mut wiring = default_tree_for(Workspace::Wiring);
    assert_eq!(w.open(&mut wiring, Pane::WiringWorkbench), None, "the only document of the workspace");
    assert!(w.open(&mut wiring, Pane::WiringChecklist).is_some());
    assert_eq!(w.find(Pane::WiringWorkbench), None);
}

#[test]
fn panes_move_between_windows_and_back() {
    let mut main = default_tree_for(Workspace::Panel);
    let mut w = PaneWindows::default();
    let a = w.open(&mut main, Pane::LayoutView).unwrap();
    let b = w.open(&mut main, Pane::LayoutProperties).unwrap();
    assert!(w.move_to(&mut main, Pane::LayoutProperties, a));
    assert_eq!(w.find(Pane::LayoutProperties), Some(a));
    assert!(w.get(b).is_none(), "the window left empty closed");
    assert!(w.move_to(&mut main, Pane::Navigator(LeftTab::Devices), a), "from the main window into a window");
    assert!(!w.move_to(&mut main, Pane::Page, a));
    assert!(!w.move_to(&mut main, Pane::LayoutView, 99), "no such window");
    assert_once(&main, &w);

    w.back(&mut main, Pane::LayoutView);
    assert!(dock::find(&main, Pane::LayoutView).is_some());
    assert_eq!(w.find(Pane::LayoutView), None);
    assert_once(&main, &w);
}

#[test]
fn closing_a_window_puts_its_panes_back() {
    let mut main = default_tree_for(Workspace::Panel);
    let mut w = PaneWindows::default();
    let a = w.open(&mut main, Pane::LayoutView).unwrap();
    w.move_to(&mut main, Pane::LayoutProperties, a);
    w.close(&mut main, a);
    assert!(w.is_empty());
    for p in [Pane::LayoutView, Pane::LayoutProperties] {
        assert!(dock::find(&main, p).is_some(), "{p:?}");
    }
    assert!(dock::visible(&main).contains(&Pane::LayoutView), "shown as it was in the window");
    assert_once(&main, &w);

    w.open(&mut main, Pane::LayoutView);
    w.open(&mut main, Pane::LayoutProperties);
    w.close_all(&mut main);
    assert!(w.is_empty());
    assert_once(&main, &w);
}

#[test]
fn closing_the_last_pane_of_a_window_closes_it() {
    let mut main = default_tree_for(Workspace::Panel);
    let mut w = PaneWindows::default();
    w.open(&mut main, Pane::LayoutView);
    w.remove(Pane::LayoutView);
    assert!(w.is_empty());
    assert!(dock::find(&main, Pane::LayoutView).is_none(), "closed, not docked");
}

#[test]
fn the_close_button_of_a_window_closes_its_panes() {
    // #469: the symbol editor came back as a tab of the main window.
    let mut main = default_tree_for(Workspace::Schematic);
    let mut w = PaneWindows::default();
    let a = w.open(&mut main, Pane::Tool(ToolPane::SymbolEditor)).unwrap();
    w.move_to(&mut main, Pane::Tool(ToolPane::Reports), a);
    let b = w.open(&mut main, Pane::Navigator(LeftTab::Devices)).unwrap();
    w.discard(a);
    assert_eq!(w.ids(), vec![b], "the other window stays");
    for p in [Pane::Tool(ToolPane::SymbolEditor), Pane::Tool(ToolPane::Reports)] {
        assert!(dock::find(&main, p).is_none(), "{p:?} closed, not docked");
        assert_eq!(w.find(p), None);
    }
    assert_once(&main, &w);
}

#[test]
fn saved_windows_are_read_and_tidied() {
    let mut main = default_tree_for(Workspace::Panel);
    let mut w = PaneWindows::default();
    let a = w.open(&mut main, Pane::LayoutView).unwrap();
    w.get_mut(a).unwrap().geometry = Some(Geometry { pixels: [3840.0, 229.0], pixels_per_point: 1.0, size: [1200.0, 1880.0] });
    w.get_mut(a).unwrap().maximized = true;
    let read = PaneWindows::from_json(&w.to_json(), &main);
    assert_eq!(read, w);

    // A pane docked in the main window and the page are dropped from the windows.
    let mut broken = w.clone();
    dock::show(&mut broken.get_mut(a).unwrap().tree, Pane::Page);
    dock::show(&mut broken.get_mut(a).unwrap().tree, Pane::LayoutSpaces);
    broken.list.push(broken.list[0].clone());
    let tidy = PaneWindows::from_json(&broken.to_json(), &main);
    assert_eq!(tidy.list.len(), 1);
    assert_eq!(tidy.panes(), vec![Pane::LayoutView]);
    let other = default_tree_for(Workspace::Panel);
    assert!(PaneWindows::from_json(&w.to_json(), &other).is_empty(), "the view is docked in that tree");
    assert!(PaneWindows::from_json("not json", &main).is_empty());
}

#[test]
fn the_start_page_of_earlier_versions_leaves_the_windows() {
    let mut main = default_tree_for(Workspace::Schematic);
    let mut w = PaneWindows::default();
    let a = w.open(&mut main, Pane::Tool(ToolPane::Reports)).unwrap();
    dock::show(&mut w.get_mut(a).unwrap().tree, Pane::Tool(ToolPane::Start));
    let read = PaneWindows::from_json(&w.to_json(), &main);
    assert_eq!(read.panes(), vec![Pane::Tool(ToolPane::Reports)], "File › Start took its place");
}

#[test]
fn a_window_keeps_its_pixels_on_monitors_of_another_scale() {
    // On the upright monitor at 100 % beside a 4K one at 150 %.
    let g = Geometry::of([3840.0, 229.0], [1200.0, 1880.0], 1.0);
    assert_eq!(g.pixels, [3840.0, 229.0]);
    // A window that opened on the 4K monitor goes to the same pixels.
    assert_eq!(g.position(1.5), [2560.0, 229.0 / 1.5]);
    assert!(g.holds([3840.0, 229.0], [1200.0, 1880.0], 1.0));
    assert!(!g.holds([3840.0, 229.0], [1200.0, 1880.0], 1.5), "on other pixels");
    assert!(!g.holds([3840.0, 229.0], [1880.0, 1200.0], 1.0), "turned sideways");
    assert!(g.holds([3841.0, 228.0], [1200.5, 1879.5], 1.0), "rounded by the system");
    // A window on the 4K monitor, with the zoom of the UI.
    let g = Geometry::of([100.0, 50.0], [800.0, 600.0], 1.5 * 1.25);
    assert_eq!(g.pixels, [187.5, 93.75]);
    assert!(g.holds(g.position(1.875), [800.0, 600.0], 1.875));
}
