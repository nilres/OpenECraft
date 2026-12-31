use super::*;
use crate::model::PageKind;

fn project(names: &[&str]) -> Project {
    let mut prj = Project::default();
    prj.pages.clear();
    for (i, name) in names.iter().enumerate() {
        prj.pages.push(Page::new(i as u64 + 1, name, "", PageKind::Schematic));
    }
    prj
}

fn names(prj: &Project) -> Vec<&str> {
    prj.pages.iter().map(|p| p.name.as_str()).collect()
}

#[test]
fn a_change_of_the_setting_renames_the_subpages_in_place() {
    let mut prj = project(&["1", "3", "3.b", "3.a", "3.aa", "4.1", "5.x1", "6.a.b"]);
    let ids: Vec<u64> = prj.pages.iter().map(|p| p.id).collect();
    assert_eq!(set_style(&mut prj, SubpageStyle::Numbers), Ok(3));
    assert_eq!(names(&prj), ["1", "3", "3.2", "3.1", "3.27", "4.1", "5.x1", "6.a.b"]);
    assert_eq!(set_style(&mut prj, SubpageStyle::UpperCase), Ok(4));
    assert_eq!(names(&prj), ["1", "3", "3.B", "3.A", "3.AA", "4.A", "5.x1", "6.a.b"]);
    assert_eq!(set_style(&mut prj, SubpageStyle::LowerCase), Ok(4));
    assert_eq!(names(&prj), ["1", "3", "3.b", "3.a", "3.aa", "4.a", "5.x1", "6.a.b"]);
    assert_eq!(set_style(&mut prj, SubpageStyle::None), Ok(0));
    assert_eq!(names(&prj), ["1", "3", "3.b", "3.a", "3.aa", "4.a", "5.x1", "6.a.b"]);
    assert!(allowed(&prj).is_err());
    assert_eq!(prj.pages.iter().map(|p| p.id).collect::<Vec<_>>(), ids, "no page moved");
}

#[test]
fn the_page_number_in_a_section_is_no_suffix() {
    let mut prj = project(&["1"]);
    assert_eq!(style(&prj), SubpageStyle::Numbers);
    let section = sections::add(&mut prj, 0, "");
    assert_eq!(style(&prj), SubpageStyle::LowerCase, "without a setting, once there are sections");
    let number = sections::full_number(&prj, section);
    for name in ["2", "2.a"] {
        let id = prj.new_id();
        let mut page = Page::new(id, &format!("{number}.{name}"), "", PageKind::Schematic);
        page.section = section;
        prj.pages.push(page);
    }
    assert_eq!(set_style(&mut prj, SubpageStyle::Numbers), Ok(1));
    assert_eq!(names(&prj), ["1".to_string(), format!("{number}.2"), format!("{number}.2.1")]);
}

#[test]
fn two_pages_that_would_get_one_name_are_named_and_nothing_changes() {
    let mut prj = project(&["3.a", "3.1"]);
    let before = prj.clone();
    let e = set_style(&mut prj, SubpageStyle::UpperCase).unwrap_err();
    assert!(e.contains("3.a") && e.contains("3.1") && e.contains("3.A"), "{e}");
    assert!(prj == before);
    // In another structure they are two pages.
    prj.pages[1].function = "A2".into();
    assert_eq!(set_style(&mut prj, SubpageStyle::UpperCase), Ok(2));
}

#[test]
fn a_released_page_and_the_pages_of_a_report_keep_their_names() {
    let mut prj = project(&["3.a", "3.b", "R1.a"]);
    prj.pages[0].locked = true;
    prj.pages[2].kind = PageKind::Report(crate::model::ReportKind::BillOfMaterials.into());
    assert_eq!(set_style(&mut prj, SubpageStyle::Numbers), Ok(1));
    assert_eq!(names(&prj), ["3.a", "3.2", "R1.a"]);
}

#[test]
fn a_new_subpage_takes_the_next_suffix_of_the_style() {
    let used = |s: &[&str]| s.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(next(SubpageStyle::Numbers, &used(&["1", "4"])), "5");
    assert_eq!(next(SubpageStyle::LowerCase, &used(&["a", "c"])), "b");
    assert_eq!(next(SubpageStyle::UpperCase, &used(&["A"])), "B");
    assert_eq!((letters(0), letters(26)), ("a".into(), "aa".into()));
}

#[test]
fn the_setting_is_read_back_and_left_out_without_a_choice() {
    let mut prj = project(&["1"]);
    assert!(!serde_json::to_string(&prj.structures).unwrap().contains("subpages"));
    for style in SubpageStyle::ALL {
        prj.structures.subpages = Some(style);
        let text = serde_json::to_string(&prj.structures).unwrap();
        assert_eq!(serde_json::from_str::<crate::model::structure::Structures>(&text).unwrap().subpages, Some(style));
        assert_eq!(SubpageStyle::from_key(style.key()), Some(style));
    }
}
