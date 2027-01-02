use super::*;
use crate::model::PageKind;

/// Pages `(function, location, document kind)` named 1, 2, 3 …
fn project(pages: &[(&str, &str, &str)]) -> Project {
    let mut prj = Project::default();
    prj.pages.clear();
    for (i, (f, l, d)) in pages.iter().enumerate() {
        let mut pg = Page::new(i as u64 + 1, &(i + 1).to_string(), "", PageKind::Schematic);
        (pg.function, pg.location) = (f.to_string(), l.to_string());
        if !d.is_empty() {
            pg.designation.insert("document".into(), d.to_string());
        }
        prj.pages.push(pg);
    }
    prj
}

fn all(prj: &Project) -> Vec<usize> {
    (0..prj.pages.len()).collect()
}

/// `designation: pages` of every group, indented by depth.
fn shape(groups: &[Group]) -> Vec<String> {
    flatten(groups).into_iter().map(|(d, g)| format!("{}{}: {:?}", "  ".repeat(d), g.designation, g.pages)).collect()
}

#[test]
fn without_levels_the_pages_are_grouped_by_their_designation() {
    let prj = project(&[("A1", "", "EFS"), ("", "", ""), ("A1", "", "EMA"), ("A1", "", "EFS")]);
    assert!(levels(&prj.structures).is_empty());
    assert_eq!(shape(&tree(&prj, &all(&prj))), ["=A1&EFS: [0, 3]", ": [1]", "=A1&EMA: [2]"]);
}

#[test]
fn levels_nest_the_groups_and_skip_missing_values() {
    let mut prj = project(&[("F1", "MC", "EAA"), ("F1", "MC", "EFS"), ("F1", "", "EFS"), ("", "", ""), ("F2", "MC", "EFS"), ("F1", "MC", "EFS")]);
    prj.structures.page_tree = vec!["=".into(), "location".into(), "document".into(), "nonsense".into(), "function".into()];
    assert_eq!(levels(&prj.structures), [Level::Aspect(Aspect::Function), Level::Aspect(Aspect::Location), Level::Page(page_aspect("document").unwrap())]);
    let groups = tree(&prj, &all(&prj));
    assert_eq!(
        shape(&groups),
        [
            "=F1: []",
            "  =F1+MC: []",
            "    =F1+MC&EAA: [0]",
            "    =F1+MC&EFS: [1, 5]",
            // Without location the document kind is the next level.
            "  =F1&EFS: [2]",
            ": [3]",
            "=F2: []",
            "  =F2+MC: []",
            "    =F2+MC&EFS: [4]",
        ]
    );
    // Only the pages shown.
    assert_eq!(shape(&tree(&prj, &[4])), ["=F2: []", "  =F2+MC: []", "    =F2+MC&EFS: [4]"]);
}

#[test]
fn groups_are_titled_with_their_descriptions() {
    let mut prj = project(&[("F1", "MC", "EFS")]);
    prj.structures.define(Aspect::Function, "F1", "Feeder");
    prj.structures.define_code("document", "EFS", "Circuit diagrams", None);
    let flat = tree(&prj, &[0]);
    assert_eq!(title(&prj, &flat[0]), "=F1+MC&EFS  Feeder, Circuit diagrams");
    prj.structures.page_tree = vec!["document".into()];
    assert_eq!(title(&prj, &tree(&prj, &[0])[0]), "&EFS  Circuit diagrams");
    assert_eq!((Level::from_key("&").unwrap().title_key(), Level::from_key("+").unwrap().title_key()), ("Document kind", "Location"));
}

#[test]
fn pages_are_sorted_by_their_designation_within_sections() {
    let mut prj = project(&[("F2", "", "EFS"), ("F1", "", "EMA"), ("F1", "", "EFS"), ("", "", ""), ("F1", "", "EAA"), ("F1", "", "EFS")]);
    prj.pages[2].name = "10".into();
    prj.structures.define_code("document", "EAA", "", None);
    prj.structures.define_code("document", "EFS", "", None);
    let names = |prj: &Project| prj.pages.iter().map(crate::structure::page_full_name).collect::<Vec<_>>();
    // Without levels: all aspects, the codes in their order, then the page numbers.
    assert!(sort_pages(&mut prj));
    assert_eq!(names(&prj), ["4", "=F1&EAA/5", "=F1&EFS/6", "=F1&EFS/10", "=F1&EMA/2", "=F2&EFS/1"]);
    assert!(!sort_pages(&mut prj), "sorted already");
    // The levels of the page tree come first.
    prj.structures.page_tree = vec!["document".into()];
    assert!(sort_pages(&mut prj));
    assert_eq!(names(&prj), ["4", "=F1&EAA/5", "=F2&EFS/1", "=F1&EFS/6", "=F1&EFS/10", "=F1&EMA/2"]);
    // Sections keep their order.
    let s = crate::sections::add(&mut prj, 0, "");
    prj.pages[0].section = s;
    crate::sections::sort_pages(&mut prj);
    sort_pages(&mut prj);
    assert_eq!(prj.pages.last().map(|p| p.name.as_str()), Some("4"));
}

#[test]
fn the_page_type_is_a_level_alone_and_below_the_structure() {
    let mut prj = project(&[("F1", "", ""), ("F1", "", ""), ("F2", "", ""), ("", "", "")]);
    prj.page_types.push(crate::model::page_types::PageType { key: "draft".into(), name: "Draft".into(), base: "schematic".into(), ..Default::default() });
    prj.pages[1].type_key = "draft".into();
    prj.pages[2].kind = PageKind::Overview;
    prj.structures.page_tree = vec!["page_type".into()];
    let alone = levels(&prj.structures);
    assert_eq!(alone, [Level::Type]);
    let groups = tree(&prj, &all(&prj));
    assert_eq!(shape(&groups), ["[schematic]: [0, 3]", "[draft]: [1]", "[overview]: [2]"]);
    assert_eq!(groups.iter().map(|g| title(&prj, g)).collect::<Vec<_>>(), ["Schematic", "Draft", "Overview"]);
    // The groups do not say the structure: the pages do.
    assert_eq!((name_in(&prj, &alone, &prj.pages[0]).as_str(), name_in(&prj, &alone, &prj.pages[3]).as_str()), ("=F1/1", "4"));
    prj.structures.page_tree = vec!["function".into(), "page_type".into()];
    assert_eq!(shape(&tree(&prj, &all(&prj))), ["=F1: []", "  =F1[schematic]: [0]", "  =F1[draft]: [1]", "=F2: []", "  =F2[overview]: [2]", "[schematic]: [3]"]);
    assert_eq!(name_in(&prj, &levels(&prj.structures), &prj.pages[0]), "1");
}

/// The type is no part of the designation the pages are sorted by.
#[test]
fn a_tree_by_page_type_sorts_the_pages_by_their_designation() {
    let mut prj = project(&[("F2", "", ""), ("F1", "", ""), ("F1", "", "")]);
    prj.pages[1].kind = PageKind::Overview;
    prj.structures.page_tree = vec!["page_type".into()];
    assert!(sort_pages(&mut prj));
    assert_eq!(prj.pages.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["2", "3", "1"]);
}
