use super::*;
use openecraft_core::sample::demo_project;

#[test]
fn a_move_or_a_rename_keeps_the_shape() {
    let mut prj = demo_project();
    let before = of(&prj);
    prj.info.name = "Other".into();
    let page = prj.pages.iter().position(|p| !p.symbols.is_empty()).unwrap();
    prj.pages[page].symbols[0].pos.x += 10.0;
    prj.pages[page].symbols[0].tag = "-K99".into();
    assert_eq!(of(&prj), before);
}

#[test]
fn adding_deleting_or_reordering_changes_the_shape() {
    let base = demo_project();
    let (before, page) = (of(&base), base.pages.iter().position(|p| p.symbols.len() > 1).unwrap());
    let mut deleted_page = base.clone();
    deleted_page.pages.remove(page);
    let mut deleted_symbol = base.clone();
    deleted_symbol.pages[page].symbols.remove(0);
    let mut swapped = base.clone();
    swapped.pages[page].symbols.swap(0, 1);
    let mut swapped_pages = base.clone();
    swapped_pages.pages.swap(0, page);
    for (what, prj) in [("a page", deleted_page), ("a symbol", deleted_symbol), ("two symbols", swapped), ("two pages", swapped_pages)] {
        assert_ne!(of(&prj), before, "{what}");
    }
}
