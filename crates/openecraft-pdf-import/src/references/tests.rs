use super::*;

#[test]
fn references_name_a_sheet_and_a_column() {
    let to = |r: &str, own: &str| target(r, own).map(|(a, b, c)| format!("{a}|{b}|{c}"));
    assert_eq!(to("/2.2", "=S1").as_deref(), Some("=S1|2|2"));
    assert_eq!(to("=.7/06.0", "=S1.1").as_deref(), Some("=S1.7|6|0"));
    assert_eq!(to("+P1/1.6", "").as_deref(), Some("+P1|1|6"));
    assert_eq!(to("3.0", "").as_deref(), Some("|3|0"));
    assert_eq!(to("L1", ""), None);
}

#[test]
fn bookmarks_name_sheets() {
    assert_eq!(structured("=S1.1&EFS/1 Drive"), Some(("=S1.1".into(), "1".into())));
    assert_eq!(structured("=S1+A/12"), Some(("=S1+A".into(), "12".into())));
    assert_eq!(structured("=S1 drive/2"), None);
    assert_eq!(structured("=S1/2a"), None);
}
