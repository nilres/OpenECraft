use super::*;
use crate::model::{Page, PageKind};
use crate::structure::{find_page, PageNumbers};

fn project(pages: &[(&str, &str)]) -> Project {
    let mut prj = Project { pages: Default::default(), ..Default::default() };
    for (k, (function, name)) in pages.iter().enumerate() {
        let mut pg = Page::new(k as u64 + 1, name, "", PageKind::Schematic);
        pg.function = (*function).into();
        prj.pages.push(pg);
    }
    prj
}

#[test]
fn a_name_several_pages_have_fails_with_a_typed_error_naming_them() {
    let prj = project(&[("A1", "1"), ("A2", "1"), ("A2", "2")]);
    let err = find_page(&prj, "1").unwrap_err();
    assert_eq!(err, PageNameError::Ambiguous { name: "1".into(), pages: vec!["=A1/1".into(), "=A2/1".into()] });
    assert_eq!(err.kind(), ErrorKind::NameConflict);
    let text = String::from(err);
    assert!(text.contains("=A1/1") && text.contains("=A2/1"), "{text}");
    assert_eq!(openecraft_base::error_kind::kind_of(&text), ErrorKind::NameConflict);
}

#[test]
fn a_taken_name_names_the_page_that_has_it() {
    let mut prj = project(&[("A1", "1"), ("", "2")]);
    assert_eq!(check(&prj, None, " 2 ", ""), Err(PageNameError::Taken { name: "2".into(), page: "2".into() }));
    assert_eq!(check(&prj, None, "1", ""), Err(PageNameError::Taken { name: "1".into(), page: "=A1/1".into() }));
    assert_eq!(check(&prj, Some(1), "2", "").as_deref(), Ok("2"), "the page itself does not take its name");
    prj.structures.page_numbers = PageNumbers::PerDesignation;
    assert_eq!(check(&prj, None, "1", "").as_deref(), Ok("1"), "per designation another structure may have it");
}

#[test]
fn the_form_of_a_name_is_checked_with_its_own_kind() {
    let prj = project(&[]);
    assert_eq!(check(&prj, None, "  ", ""), Err(PageNameError::Empty));
    for (name, err) in [
        (".a", PageNameError::EmptyCounter(".a".into())),
        ("3.", PageNameError::IncorrectSubcounter("3.".into())),
        ("3..a", PageNameError::IncorrectSubcounter("3..a".into())),
        ("3/4", PageNameError::IncorrectParts("3/4".into())),
        ("3,4", PageNameError::IncorrectParts("3,4".into())),
        ("=A1", PageNameError::IncorrectParts("=A1".into())),
        ("&EFS", PageNameError::IncorrectParts("&EFS".into())),
    ] {
        assert_eq!(check(&prj, None, name, ""), Err(err.clone()), "{name}");
        assert_eq!(err.kind(), ErrorKind::OutOfRange);
    }
    for name in ["3", "3.a", "1.2.a", "C-1", "12A"] {
        assert_eq!(check(&prj, None, name, "").as_deref(), Ok(name));
    }
}

#[test]
fn the_page_separator_of_the_project_is_part_of_a_name() {
    let mut prj = project(&[]);
    prj.structures.page_separator = Some(",".into());
    assert_eq!(check(&prj, None, "C,1", "").as_deref(), Ok("C,1"));
    assert_eq!(check(&prj, None, "C;1", ""), Err(PageNameError::IncorrectParts("C;1".into())));
    assert_eq!(check(&prj, None, "C/1", ""), Err(PageNameError::IncorrectParts("C/1".into())));
}

#[test]
fn page_numbers_are_printed_with_zeros_and_found_so() {
    let mut prj = Project::default();
    prj.pages.clear();
    for (i, name) in ["7", "3.a", "0012", "x"].iter().enumerate() {
        prj.pages.push(crate::model::Page::new(i as u64 + 1, name, "", crate::model::PageKind::Schematic));
    }
    prj.pages[0].function = "A1".into();
    let printed = |prj: &Project| (0..4).map(|i| prj.printed_page_name(i, &prj.page_full_name(&prj.pages[i]))).collect::<Vec<_>>();
    assert_eq!(printed(&prj), ["=A1/7", "3.a", "0012", "x"]);
    prj.structures.page_name_length = 3;
    assert_eq!(printed(&prj), ["=A1/007", "3.a", "012", "x"], "zeros typed do not count");
    for (name, page) in [("7", 0), ("007", 0), ("=A1/007", 0), ("3.a", 1), ("012", 2), ("0012", 2)] {
        assert_eq!(crate::structure::find_page(&prj, name), Ok(Some(page)), "{name}");
    }
    assert_eq!(crate::structure::find_page(&prj, "0007"), Ok(None));
    prj.structures.page_name_length = 5;
    assert_eq!(printed(&prj), ["=A1/00007", "003.a", "00012", "x"], "the sub-page counts");
    prj.structures.page_name_length = 3;
    for (name, shown) in [("0", "000"), ("00.a", "0.a"), ("0.b", "0.b")] {
        prj.pages[3].name = name.into();
        assert_eq!(prj.printed_page_name(3, name), shown);
    }
    prj.pages[3].name = "x".into();
    assert!(crate::frame::reference(&prj, 0, crate::geom::p(50.0, 50.0)).starts_with("/007."));
    let get = |key: &str| crate::properties::get(&prj, &crate::properties::Object::Page(prj.pages[1].id), key);
    assert_eq!((get("page.printed_name"), get("page.name"), get("page.counter")), ("3.a".into(), "3.a".into(), "2".into()));
}

#[test]
fn pages_with_the_same_value_are_counted_and_named() {
    use crate::properties::{get, put, Object, PAGES_ALIKE_BY};
    let mut prj = Project::default();
    prj.pages.clear();
    for (i, location) in ["CAB1", "CAB2", "CAB1", ""].iter().enumerate() {
        let mut page = crate::model::Page::new(i as u64 + 1, &(i + 1).to_string(), "", crate::model::PageKind::Schematic);
        page.location = location.to_string();
        prj.pages.push(page);
    }
    let of = |prj: &Project, i: usize| ["page.alike_count", "page.alike_names", "page.alike_counter"].map(|key| get(prj, &Object::Page(prj.pages[i].id), key));
    assert_eq!(of(&prj, 0), ["", "", ""], "no property is named");
    put(&mut prj, &Object::Project, PAGES_ALIKE_BY, "page.location");
    assert_eq!(of(&prj, 0), ["2", "+CAB1/1, +CAB1/3", "1"]);
    assert_eq!(of(&prj, 2), ["2", "+CAB1/1, +CAB1/3", "2"]);
    assert_eq!(of(&prj, 1), ["1", "+CAB2/2", "1"]);
    assert_eq!(of(&prj, 3), ["", "", ""], "a page without a value is like no other");
    // A count that would count itself, and a property there is none of, give nothing.
    for key in ["page.alike_count", "no.such"] {
        put(&mut prj, &Object::Project, PAGES_ALIKE_BY, key);
        assert_eq!(of(&prj, 0), ["", "", ""], "{key}");
    }
    put(&mut prj, &Object::Project, PAGES_ALIKE_BY, "page.location");
    assert_eq!(of(&prj, 0)[0], "2", "the next question is answered again");
}
