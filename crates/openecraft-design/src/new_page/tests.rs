use super::*;
use crate::structure::PageNumbers;
use openecraft_base::error_kind::{kind_of, ErrorKind};

/// Page `1` with properties of its own and page `2` without.
fn project() -> Project {
    let mut prj = Project::new_default();
    prj.pages.clear();
    for name in ["1", "2"] {
        let id = prj.new_id();
        prj.pages.push(Page::new(id, name, "", PageKind::Schematic));
    }
    let pg = &mut prj.pages[0];
    Dt::parse_structure("=A1+CAB1").apply_to(pg);
    pg.designation.insert("document".into(), "EFS".into());
    pg.description = "Pumps".into();
    pg.kind = PageKind::Overview;
    pg.scale = 50.0;
    pg.frame = "A2".into();
    pg.title_block = "Own".into();
    pg.grid = 5.0;
    prj
}

#[test]
fn a_page_like_another_has_its_properties_and_the_next_free_name() {
    let mut prj = project();
    let i = NewPage::like(&prj, 0).create(&mut prj, 1).unwrap();
    let pg = &prj.pages[i];
    assert_eq!((i, pg.name.as_str(), pg.description.as_str(), pg.kind), (1, "3", "Pumps", PageKind::Overview));
    assert_eq!((pg.function.as_str(), pg.location.as_str(), pg.designation["document"].as_str()), ("A1", "CAB1", "EFS"));
    assert_eq!((pg.frame.as_str(), pg.title_block.as_str(), pg.scale), ("A2", "Own", 50.0));
    assert_eq!(pg.grid, 0.0, "the grid size is not taken over");
    assert_ne!(pg.id, prj.pages[0].id);
}

#[test]
fn cleared_fields_keep_type_name_section_and_scale() {
    let prj = project();
    let mut new = NewPage::like(&prj, 0);
    new.name = Some("7".into());
    new.clear();
    assert_eq!(new, NewPage { kind: PageKind::Overview, name: Some("7".into()), scale: 50.0, ..NewPage::default() });
}

#[test]
fn several_pages_in_a_row_count_on_from_a_typed_name() {
    let mut prj = project();
    let mut new = NewPage::like(&prj, 1);
    new.name = Some(" 10 ".into());
    let first = new.create(&mut prj, 2).unwrap();
    new.name = None;
    let second = new.create(&mut prj, first + 1).unwrap();
    assert_eq!((prj.pages[first].name.as_str(), prj.pages[second].name.as_str()), ("10", "11"));
}

#[test]
fn names_count_in_the_structure_when_the_project_says_so() {
    let mut prj = project();
    prj.structures.page_numbers = PageNumbers::PerDesignation;
    let mut new = NewPage::like(&prj, 0);
    assert_eq!(new.next_name(&prj), "2");
    new.structure = Dt::parse_structure("=A9");
    let i = new.create(&mut prj, 2).unwrap();
    assert_eq!((prj.pages[i].name.as_str(), prj.pages[i].function.as_str()), ("1", "A9"));
}

#[test]
fn a_taken_name_or_a_wrong_identifier_creates_nothing() {
    let mut prj = project();
    let before = prj.clone();
    let mut new = NewPage { name: Some("2".into()), ..NewPage::default() };
    let e = new.create(&mut prj, 1).unwrap_err();
    assert_eq!(kind_of(&e), ErrorKind::NameConflict);
    new.name = None;
    *new.structure.get_mut(structure::Aspect::Function) = "A 1".into();
    assert!(new.create(&mut prj, 1).is_err());
    assert_eq!(prj.pages, before.pages);
}
