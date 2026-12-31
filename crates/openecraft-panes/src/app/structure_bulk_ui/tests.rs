use super::*;

fn change_to(to: &str, joins: bool, error: Option<&str>) -> Change {
    Change { aspect: Aspect::Function, from: "A1".into(), to: to.into(), description: String::new(), new_description: String::new(), joins, error: error.map(String::from) }
}

#[test]
fn nothing_is_replaced_before_a_text_to_find_is_typed() {
    let mut st = BulkUi::default();
    assert_eq!(st.edit(), None);
    st.find = "A".into();
    assert!(matches!(st.edit(), Some(Edit::Replace { designations: true, descriptions: true, match_case: false, .. })));
    st.mode = Mode::UpperCase;
    assert_eq!(st.edit(), Some(Edit::UpperCase));
}

#[test]
fn a_change_that_is_not_valid_or_joins_without_leave_cannot_be_made() {
    let mut st = BulkUi::default();
    assert!(!st.ready(&[]));
    assert!(st.ready(&[change_to("B1", false, None)]));
    assert!(!st.ready(&[change_to("B1", false, None), change_to("B 1", false, Some("blank"))]));
    assert!(!st.ready(&[change_to("B1", true, None)]));
    st.merge = true;
    assert!(st.ready(&[change_to("B1", true, None)]));
}
