use super::*;

#[test]
fn the_edges_resize_the_window_all_around() {
    let window = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1200.0, 800.0));
    let all = edges(window, EDGE);
    for (direction, rect, _) in &all {
        assert!(window.contains_rect(*rect), "{direction:?} outside the window");
        assert!(rect.width() >= EDGE && rect.height() >= EDGE, "{direction:?} too thin");
    }
    // Every point of the border resizes in the direction of its edge or corner.
    let at = |p: egui::Pos2| all.iter().find(|(_, r, _)| r.contains(p)).map(|(d, _, _)| *d);
    assert_eq!(at(egui::pos2(1.0, 1.0)), Some(ResizeDirection::NorthWest));
    assert_eq!(at(egui::pos2(600.0, 1.0)), Some(ResizeDirection::North));
    assert_eq!(at(egui::pos2(1199.0, 400.0)), Some(ResizeDirection::East));
    assert_eq!(at(egui::pos2(1199.0, 799.0)), Some(ResizeDirection::SouthEast));
    assert_eq!(at(egui::pos2(600.0, 799.0)), Some(ResizeDirection::South));
    assert_eq!(at(egui::pos2(1.0, 400.0)), Some(ResizeDirection::West));
    assert_eq!(at(egui::pos2(600.0, 400.0)), None, "the inside is the app's");
    for x in [0.5, 300.0, 1199.5] {
        for y in [0.5, 799.5] {
            assert!(at(egui::pos2(x, y)).is_some(), "{x} {y}");
        }
    }
    for (i, (a, ra, _)) in all.iter().enumerate() {
        for (b, rb, _) in &all[i + 1..] {
            assert!(!ra.intersects(*rb) || ra.intersect(*rb).area() == 0.0, "{a:?} and {b:?} overlap");
        }
    }
}

#[test]
fn only_the_main_window_on_the_desktop_has_the_title_bar_of_the_app() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx));
    // The browser: no windows of the system, no title bar to draw.
    app.own_windows = false;
    assert!(!app.own_title_bar());
    app.own_windows = true;
    assert_eq!(app.own_title_bar(), openecraft_ui::io::OWN_TITLE_BAR);
}
