//! The checks of a subproject, whose functions refer to the main project (roadmap F07.5).

use openecraft_analysis::checked_analysis;
use openecraft_core::model::*;
use openecraft_core::references::external;
use openecraft_core::sample::demo_project;
use openecraft_core::subproject::extract;

const ALONE: [&str; 2] = ["auxiliary function(s) without main function", "has no counterpart"];

fn alone(prj: &Project) -> Vec<String> {
    checked_analysis(prj).issues.iter().map(|i| i.message()).filter(|m| ALONE.iter().any(|a| m.contains(a))).collect()
}

#[test]
fn a_counterpart_in_the_main_project_is_not_reported_as_missing() {
    let main = demo_project();
    let mut spared = 0;
    for page in &main.pages {
        if page.kind != PageKind::Schematic {
            continue;
        }
        let mut sub = extract(&mut main.clone(), "Part", "", &[page.id], "").unwrap();
        assert_eq!(alone(&sub), Vec::<String>::new(), "page {}", page.name);
        // Without the references the checks find them.
        sub.subprojects.parent.as_mut().unwrap().references.clear();
        spared += alone(&sub).len();
    }
    assert!(spared > 0);
}

#[test]
fn a_new_contact_or_point_without_counterpart_is_still_reported() {
    let main = demo_project();
    let page = main.pages.iter().find(|p| p.symbols.iter().any(|s| s.sym == "no")).unwrap();
    let mut sub = extract(&mut main.clone(), "Part", "", &[page.id], "").unwrap();
    let mut contact = page.symbols.iter().find(|s| s.sym == "no").unwrap().clone();
    contact.id = sub.new_id();
    contact.tag = "-K999".into();
    let point = SymbolInst { id: sub.new_id(), sym: "intr".into(), label: "New".into(), pos: contact.pos, ..Default::default() };
    assert!(external::of(&sub, &contact).is_none());
    sub.pages[0].symbols.extend([contact, point]);
    assert_eq!(alone(&sub).len(), 2, "{:?}", alone(&sub));
}
