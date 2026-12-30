use super::*;

#[test]
fn a_changing_text_becomes_a_field_of_the_page() {
    let page = |name: &str| Page { name: name.into(), ..Page::default() };
    let pages = [page("2"), page("3")];
    let list: Vec<&Page> = pages.iter().collect();
    assert_eq!(field(&["Sheet: 2/3", "Sheet: 3/3"], &list).as_deref(), Some("Sheet: {page.name}/3"));
    assert_eq!(field(&["Rev A", "Rev B"], &list), None);
}
