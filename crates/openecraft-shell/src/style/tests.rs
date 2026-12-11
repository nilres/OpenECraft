use super::*;

#[test]
fn state_colours_reach_4_5_to_1_on_the_panel_background() {
    for dark in [false, true] {
        let bg = if dark { egui::Visuals::dark() } else { egui::Visuals::light() }.panel_fill;
        let c = colors(dark);
        for (name, col) in [("error", c.error), ("warning", c.warning), ("ok", c.ok), ("lock", c.lock), ("snap", c.snap)] {
            let ratio = contrast(col, bg);
            assert!(ratio >= 4.5, "{name} on {} background: {ratio:.2}", if dark { "dark" } else { "light" });
        }
    }
}

#[test]
fn contrast_is_symmetric_and_bounded() {
    assert!((contrast(Color32::BLACK, Color32::WHITE) - 21.0).abs() < 0.01);
    assert!((contrast(Color32::WHITE, Color32::BLACK) - 21.0).abs() < 0.01);
    assert!((contrast(Color32::GRAY, Color32::GRAY) - 1.0).abs() < 0.001);
}

#[test]
fn errors_are_shown_in_the_error_colour_not_as_success() {
    for dark in [false, true] {
        let c = colors(dark);
        assert_eq!(Level::Error.color(dark, Color32::GRAY), c.error);
        assert_eq!(Level::Warning.color(dark, Color32::GRAY), c.warning);
        assert_eq!(Level::Ok.color(dark, Color32::GRAY), c.ok);
        assert_eq!(Level::Info.color(dark, Color32::GRAY), Color32::GRAY);
        assert_ne!(Level::Error.color(dark, Color32::GRAY), Level::Ok.color(dark, Color32::GRAY));
    }
}

/// Fields at rest have a frame that stands out from the pane in both themes.
#[test]
fn fields_at_rest_have_a_visible_frame() {
    for dark in [false, true] {
        let mut v = if dark { egui::Visuals::dark() } else { egui::Visuals::light() };
        frame_fields(&mut v);
        let stroke = v.widgets.inactive.bg_stroke;
        assert!(stroke.width >= 1.0);
        assert!(contrast(stroke.color, v.panel_fill) > 1.4, "dark {dark}: {}", contrast(stroke.color, v.panel_fill));
    }
}

/// The frame, the tab bars and the content of the panes can be told apart in both themes.
#[test]
fn the_zones_of_the_window_have_tones_of_their_own() {
    for v in [egui::Visuals::light(), egui::Visuals::dark()] {
        let t = tones(&v);
        assert!(contrast(t.frame, t.header) > 1.15, "frame and header, dark {}", v.dark_mode);
        assert!(contrast(t.header, t.content) > 1.08, "header and content, dark {}", v.dark_mode);
        assert!(contrast(t.frame, t.content) > 1.1, "frame and content, dark {}", v.dark_mode);
    }
}
