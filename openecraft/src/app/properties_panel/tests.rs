use super::*;
// uses of the module

#[test]
fn device_tag_field_applies_a_complete_tag_once() {
    let here = Dt { function: "A1".into(), ..Default::default() };
    // Typed relative to the page: the page structure completes it.
    assert_eq!(tag_edit("-K2", "=A1-K1", &here, false), TagEdit::Move("=A1-K2".into()));
    assert_eq!(tag_edit(" -K2 ", "=A1-K1", &here, false), TagEdit::Move("=A1-K2".into()));
    // The same device, Esc and an empty field change nothing.
    assert_eq!(tag_edit("-K1", "=A1-K1", &here, false), TagEdit::Keep);
    assert_eq!(tag_edit("-K2", "=A1-K1", &here, true), TagEdit::Keep);
    assert_eq!(tag_edit("", "=A1-K1", &here, false), TagEdit::Keep);
    assert_eq!(tag_edit("  ", "", &here, false), TagEdit::Keep);
    // Another structure typed in full is kept.
    assert_eq!(tag_edit("=B2-K1", "=A1-K1", &here, false), TagEdit::Move("=B2-K1".into()));
}

#[test]
fn device_tag_note_warns_of_an_empty_tag() {
    let here = Dt::default();
    let idx = Index::default();
    assert!(tag_note_of("", "-K1", &here, &idx).is_some_and(|(_, error)| error));
    assert!(tag_note_of("-K1", "-K1", &here, &idx).is_none());
    assert!(tag_note_of("-K9", "-K1", &here, &idx).is_some_and(|(_, error)| !error));
}

#[test]
fn connection_point_fields_fit_their_designations() {
    // One connection point (a device connection point): as wide as the other fields,
    // wider for a longer designation (padding 6: 12 points of frame, 2 for the cursor).
    assert_eq!(pin_column_widths(&[40.0], 6.0, 60.0), [120.0]);
    assert_eq!(pin_column_widths(&[150.0], 6.0, 60.0), [164.0]);
    // Several: short pins keep the narrow fields of the rows of four, longer ones
    // grow with their text up to a quarter of the row, never below two characters.
    assert_eq!(pin_column_widths(&[12.0, 45.0, 300.0], 6.0, 100.0), [32.0, 59.0, 100.0]);
    assert_eq!(pin_column_widths(&[45.0, 8.0], 6.0, 20.0), [32.0, 32.0]);
    // A larger padding (tablet mode) widens the fields by its frame.
    assert_eq!(pin_column_widths(&[45.0, 8.0], 12.0, 100.0), [71.0, 44.0]);
}

#[test]
fn connection_point_fields_line_up_in_columns() {
    // `1, 2, X2:15, 4 / 5, X4.24V, 7, 8`: one width per column, the widest of it.
    let widths = pin_column_widths(&[8.0, 8.0, 40.0, 8.0, 8.0, 50.0, 8.0, 8.0, 30.0], 6.0, 100.0);
    assert_eq!(widths, [44.0, 64.0, 54.0, 32.0]);
}

#[test]
fn a_long_designation_gets_a_field_wide_enough() {
    // `X4.24V` in the editor's body font is wider than the old fixed 32 points; its
    // text area (the field less the frame of the button padding on both sides) holds
    // it with the editor's spacing and with the larger one of tablet mode.
    let ctx = egui::Context::default();
    openecraft_shell::style::apply(&ctx);
    for tablet in [false, true] {
        openecraft_shell::style::touch(&ctx, tablet);
        let (mut width, mut padding) = (0.0, 0.0);
        ctx.run_ui(egui::RawInput::default(), |ui| {
            let font = egui::TextStyle::Body.resolve(ui.style());
            width = ui.painter().layout_no_wrap("X4.24V".into(), font, egui::Color32::WHITE).size().x;
            padding = ui.spacing().button_padding.x;
        })
        .drop_without_applying_deltas();
        assert!(width > 20.0, "{width}");
        let fields = pin_column_widths(&[8.0, width], padding, 200.0);
        assert!(fields[1] - 2.0 * padding > width, "{tablet}: {fields:?} {width}");
        assert!(pin_column_widths(&[width], padding, 200.0)[0] >= 120.0);
    }
}
