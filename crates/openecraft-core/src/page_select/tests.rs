use super::*;
use crate::sample::demo_project;

#[test]
fn names_and_ranges_select_pages_in_project_order() {
    let prj = demo_project();
    let names: Vec<&str> = prj.pages.iter().map(|p| p.name.as_str()).collect();
    assert!(names.len() >= 5, "{names:?}");
    let all = parse(&prj, "").unwrap();
    assert_eq!(all.len(), prj.pages.len());
    let sel = parse(&prj, &format!("{}, {}-{}", names[4], names[1], names[2])).unwrap();
    assert_eq!(sel, vec![1, 2, 4]);
    let back = parse(&prj, &format!("{}-{}", names[2], names[0])).unwrap();
    assert_eq!(back, vec![0, 1, 2], "reversed ranges work");
    assert_eq!(parse(&prj, &format!("{0}; {0}", names[3])).unwrap(), vec![3], "no duplicates");
    assert!(parse(&prj, "999").unwrap_err().contains("999"));
}

#[test]
fn designations_select_all_their_pages() {
    let mut prj = demo_project();
    for (i, kind) in [(1, "EFS"), (2, "EFS"), (3, "EMA")] {
        prj.pages[i].designation.insert("document".into(), kind.into());
    }
    prj.pages[2].function = "F1".into();
    assert_eq!(parse(&prj, "&EFS").unwrap(), vec![1, 2]);
    assert_eq!(parse(&prj, "&EMA, =F1").unwrap(), vec![2, 3]);
    assert_eq!(parse(&prj, "=F1&EFS").unwrap(), vec![2]);
    let full = crate::structure::page_full_name(&prj.pages[3]);
    assert!(full.starts_with("&EMA/"), "{full}");
    assert_eq!(parse(&prj, &full).unwrap(), vec![3]);
    assert!(parse(&prj, "&EXX").is_err());
}

#[test]
fn names_with_hyphens_are_found_as_a_whole() {
    let mut prj = demo_project();
    prj.pages[1].name = "2-A".into();
    assert_eq!(parse(&prj, "2-A").unwrap(), vec![1]);
    let n0 = prj.pages[0].name.clone();
    assert_eq!(parse(&prj, &format!("{n0}-2-A")).unwrap(), vec![0, 1]);
}

#[test]
fn a_page_name_several_pages_share_is_refused_in_names_and_ranges() {
    let mut prj = demo_project();
    let (a, b) = (prj.pages[0].name.clone(), prj.pages[2].name.clone());
    prj.pages[1].name = a.clone();
    prj.pages[0].function = "F1".into();
    prj.pages[1].function = "F9".into();
    assert!(parse(&prj, &a).unwrap_err().contains("=F9/"));
    assert!(parse(&prj, &format!("{a}-{b}")).unwrap_err().contains("=F9/"));
    assert_eq!(parse(&prj, &format!("=F9/{a}-{b}")).unwrap(), vec![1, 2]);
}
