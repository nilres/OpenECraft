use super::*;

#[test]
fn a_page_with_a_grid_size_of_its_own_shows_it_and_the_users_comes_back_after() {
    let mut ed = Editor::default();
    ed.grid = 4.0;
    ed.follow_page_grid(None);
    assert_eq!((ed.grid, ed.user_grid()), (4.0, 4.0));
    ed.follow_page_grid(Some(8.0));
    assert_eq!((ed.grid, ed.user_grid()), (8.0, 4.0));
    // A second page of its own does not take the place of the user's size.
    ed.follow_page_grid(Some(16.0));
    assert_eq!((ed.grid, ed.user_grid()), (16.0, 4.0));
    ed.follow_page_grid(None);
    assert_eq!((ed.grid, ed.user_grid()), (4.0, 4.0));
}

#[test]
fn the_users_grid_size_changes_beside_a_page_of_its_own() {
    let mut ed = Editor::default();
    ed.grid = 4.0;
    ed.follow_page_grid(Some(8.0));
    ed.set_user_grid(2.0);
    assert_eq!((ed.grid, ed.user_grid()), (8.0, 2.0));
    ed.follow_page_grid(None);
    assert_eq!(ed.grid, 2.0);
    ed.set_user_grid(1.0);
    assert_eq!((ed.grid, ed.user_grid()), (1.0, 1.0));
}

#[test]
fn an_editor_for_a_second_page_starts_from_the_users_grid_size() {
    let mut ed = Editor::default();
    ed.grid = 4.0;
    ed.follow_page_grid(Some(8.0));
    assert_eq!(ed.for_second_page().grid, 4.0);
}

#[test]
fn a_hand_over_gives_the_users_grid_size_to_an_editor_on_a_page_of_its_own() {
    let mut main = Editor::default();
    main.grid = 2.0;
    let mut second = main.for_second_page();
    second.follow_page_grid(Some(16.0));
    main.set_user_grid(1.0);
    main.hand_over(&mut second);
    second.follow_page_grid(Some(16.0));
    assert_eq!((second.grid, second.user_grid()), (16.0, 1.0));
    second.follow_page_grid(None);
    assert_eq!(second.grid, 1.0);
}

/// Review 3 / 4: the grid size of a page is known before the editor has drawn it: the menu shows
/// and keeps the user's size on a page of none, not the size of the page drawn last.
#[test]
fn the_grid_size_of_a_page_not_drawn_yet_is_its_own_or_the_users() {
    let mut ed = Editor::default();
    ed.grid = 4.0;
    ed.follow_page_grid(Some(8.0));
    assert_eq!(ed.grid, 8.0);
    assert_eq!(ed.grid_for(None), 4.0);
    assert_eq!(ed.grid_for(Some(16.0)), 16.0);
}
