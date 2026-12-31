use super::*;

#[test]
fn references_name_a_sheet_and_a_column() {
    let to = |r: &str, own: &str| target(r, own).map(|p| format!("{}|{}|{}{}", p.structure, p.sheet, p.column, p.row));
    assert_eq!(to("/2.2", "=S1").as_deref(), Some("=S1|2|2"));
    assert_eq!(to("=.7/06.0", "=S1.1").as_deref(), Some("=S1.7|6|0"));
    assert_eq!(to("+P1/1.6", "").as_deref(), Some("+P1|1|6"));
    assert_eq!(to("3.0", "").as_deref(), Some("|3|0"));
    assert_eq!(to("2.0/A", "").as_deref(), Some("|2|0A"));
    assert_eq!(to("/ 1.2.8", "").as_deref(), Some("|1.2|8"));
    assert_eq!(to("3.a.4", "").as_deref(), Some("|3.a|4"));
    assert_eq!(to("L1", ""), None);
    assert_eq!(to("L1.4", ""), None);
}

#[test]
fn a_title_block_with_cells_names_structure_and_sheet() {
    let block = |cells: &[(f64, f64, &str)]| {
        let texts = cells.iter().map(|(x, y, s)| Text { text: s.to_string(), at: [*x, *y], width: 1.5, size: 1.6, ..Text::default() }).collect();
        structure_block(&Page { width: 297.0, height: 210.0, texts, ..Page::default() })
    };
    let cells = [(262.3, 200.8, "="), (264.5, 200.8, "CC"), (262.3, 203.7, "+"), (264.5, 203.7, "EAA"), (283.5, 206.5, "Page"), (295.4, 206.5, "1.2"), (283.5, 209.3, "Page"), (291.2, 209.3, "8 /"), (293.5, 209.3, "11")];
    assert_eq!(block(&cells), Some(("=CC+EAA".into(), "1.2".into())));
    // Two numbers that stand alone: neither is taken.
    assert_eq!(block(&[&cells[..], &[(280.0, 212.5, "4")]].concat()), None);
}

#[test]
fn bookmarks_name_sheets() {
    assert_eq!(structured("=S1.1&EFS/1 Drive"), Some(("=S1.1".into(), "1".into())));
    assert_eq!(structured("=S1+A/12"), Some(("=S1+A".into(), "12".into())));
    assert_eq!(structured("=S1 drive/2"), None);
    assert_eq!(structured("=S1/2a"), None);
}

#[test]
fn a_place_on_the_line_between_two_fields_is_in_both() {
    let marks: Vec<(f64, String)> = (0..4).map(|k| (10.0 + 20.0 * f64::from(k), k.to_string())).collect();
    assert!(in_field(&marks, 20.0, "0") && in_field(&marks, 20.0, "1") && !in_field(&marks, 20.0, "2"));
    assert!(in_field(&marks, 28.0, "1") && !in_field(&marks, 28.0, "0"));
}
