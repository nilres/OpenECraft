use super::*;

#[test]
fn page_panes_are_numbered_from_the_page() {
    assert_eq!(pane(0), Pane::Page);
    assert_eq!(pane(2), Pane::PageView(2));
    assert_eq!(view_of(Pane::Page), Some(0));
    assert_eq!(view_of(Pane::PageView(3)), Some(3));
    assert_eq!(view_of(Pane::Properties), None);
    assert_eq!(next(&[0]), 1);
    assert_eq!(next(&[0, 4, 2]), 5);
    assert_eq!(next(&[]), 1);
}

#[test]
fn a_page_that_is_not_frozen_follows_its_own_references() {
    let views = PageViews::default();
    assert_eq!(views.jump_target(&[0]), Target::Here);
    assert_eq!(views.jump_target(&[0, 1]), Target::Here);
}

#[test]
fn a_frozen_page_sends_references_to_the_second_page_worked_in_last() {
    let mut views = PageViews::default();
    views.focus(2);
    views.focus(1);
    views.focus(0);
    views.set_frozen(0, true);
    assert!(views.is_frozen(0));
    // The second page 1 was worked in after 2.
    assert_eq!(views.jump_target(&[0, 1, 2]), Target::View(1));
    // A frozen second page is passed over, so is one that is not open.
    views.set_frozen(1, true);
    assert_eq!(views.jump_target(&[0, 1, 2]), Target::View(2));
    assert_eq!(views.jump_target(&[0, 1]), Target::New);
    // An open page pane never worked in is taken too.
    assert_eq!(views.jump_target(&[0, 1, 3]), Target::View(3));
}

#[test]
fn a_frozen_second_page_sends_references_to_the_page() {
    let mut views = PageViews::default();
    views.focus(1);
    views.set_frozen(1, true);
    assert_eq!(views.jump_target(&[0, 1]), Target::View(0));
    views.set_frozen(1, false);
    assert!(!views.is_frozen(1));
    assert_eq!(views.jump_target(&[0, 1]), Target::Here);
}

#[test]
fn a_forgotten_page_pane_starts_afresh() {
    let mut views = PageViews::default();
    views.focus(1);
    views.set_frozen(1, true);
    views.focus(0);
    views.set_frozen(0, true);
    assert_eq!(views.jump_target(&[0, 1]), Target::New);
    views.forget(1);
    assert!(!views.is_frozen(1));
    assert_eq!(views.jump_target(&[0, 1]), Target::View(1));
}
