use super::*;

#[test]
fn ctrl_and_shift_mark_pages_and_a_plain_click_forgets_them() {
    let mut m = PageMarks::default();
    assert_eq!(m.chosen(2, 5), vec![2]);
    m.click(4, 2, 5, true, false);
    assert_eq!(m.chosen(2, 5), vec![2, 4]);
    assert!(m.is_marked(4, 5) && !m.is_marked(3, 5));
    m.click(2, 2, 5, true, false);
    assert_eq!(m.chosen(2, 5), vec![4]);
    m.click(0, 3, 5, false, true);
    assert_eq!(m.chosen(3, 5), vec![0, 1, 2, 3]);
    // Another number of pages: the marks are forgotten.
    assert_eq!(m.chosen(3, 6), vec![3]);
    assert!(!m.is_marked(0, 6));
    m.click(1, 3, 5, false, false);
    assert_eq!(m.chosen(1, 5), vec![1]);
    assert!(m.chosen(7, 5).is_empty());
}
