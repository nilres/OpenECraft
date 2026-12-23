use super::*;
use openecraft_core::sample::demo_project;

/// Pages of a function, a location and a name each, in a tree by the levels.
fn project(levels: &[&str], pages: &[(&str, &str, &str)]) -> Project {
    let mut prj = demo_project();
    prj.structures.page_tree = levels.iter().map(|l| l.to_string()).collect();
    prj.pages.truncate(pages.len());
    for (page, (function, location, name)) in prj.pages.iter_mut().zip(pages) {
        page.designation.clear();
        (page.function, page.location, page.name) = (function.to_string(), location.to_string(), name.to_string());
    }
    prj
}

const PAGES: [(&str, &str, &str); 4] = [("A1", "CAB1", "1"), ("A1", "CAB2", "1"), ("A2", "", "1"), ("", "", "1")];

fn named(prj: &Project, folders: bool) -> Vec<String> {
    names(prj, &(0..prj.pages.len()).collect::<Vec<_>>(), "dxf", folders)
}

#[test]
fn the_folders_are_those_of_the_page_tree() {
    assert_eq!(named(&project(&["=", "+"], &PAGES), true), ["=A1/+CAB1/1.dxf", "=A1/+CAB2/1.dxf", "=A2/1.dxf", "1.dxf"]);
    // The location above the function.
    assert_eq!(named(&project(&["+", "="], &PAGES), true), ["+CAB1/=A1/1.dxf", "+CAB2/=A1/1.dxf", "=A2/1.dxf", "1.dxf"]);
    // A location the tree does not show stays in the name.
    assert_eq!(named(&project(&["="], &PAGES), true), ["=A1/=A1+CAB1_1.dxf", "=A1/=A1+CAB2_1.dxf", "=A2/1.dxf", "1.dxf"]);
    // Without levels the tree has a group per designation.
    assert_eq!(named(&project(&[], &PAGES), true), ["=A1+CAB1/1.dxf", "=A1+CAB2/1.dxf", "=A2/1.dxf", "1.dxf"]);
    assert_eq!(named(&project(&["=", "+"], &PAGES), false), ["=A1+CAB1_1.dxf", "=A1+CAB2_1.dxf", "=A2_1.dxf", "1.dxf"]);
}

#[test]
fn no_name_is_there_twice() {
    // Folders that differ in the case of letters are one on Windows and macOS.
    let pages = [("A1", "", "p"), ("a1", "", "P"), ("A1", "", "p (2)"), ("A1", "", "p")];
    assert_eq!(named(&project(&["="], &pages), true), ["=A1/p.dxf", "=a1/P (2).dxf", "=A1/p (2) (2).dxf", "=A1/p (3).dxf"]);
}

#[test]
fn a_name_stays_inside_its_folder() {
    let pages = [("..", "", "../../x"), ("a/b", "", "..")];
    for name in named(&project(&["="], &pages), true) {
        assert_eq!(name.matches('/').count(), 1, "{name}");
        assert!(name.split('/').all(|part| !part.starts_with('.')), "{name}");
    }
}
