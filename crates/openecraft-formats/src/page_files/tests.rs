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
    names(prj, &(0..prj.pages.len()).collect::<Vec<_>>(), "dxf", Naming { folders, pattern: "" })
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

#[test]
fn a_pattern_names_the_files_and_their_folders() {
    let mut prj = project(&["=", "+"], &PAGES);
    prj.info.name = "Pump".into();
    prj.info.properties.insert("lot".into(), "7".into());
    for (page, text) in prj.pages.iter_mut().zip(["Feed", "Drive 1/2", "", ".."]) {
        page.description = text.into();
    }
    let named = |folders, pattern| names(&prj, &[0, 1, 2, 3], "pdf", Naming { folders, pattern });
    // A slash in a value makes no folder, a folder without a value is left out.
    assert_eq!(named(false, "{project}/{page.location}/{page.name} {page.description}"), ["Pump/CAB1/1 Feed.pdf", "Pump/CAB2/1 Drive 1_2.pdf", "Pump/1.pdf", "Pump/1 (2).pdf"]);
    // Without a value the file has the name of the page.
    assert_eq!(named(false, "{page.description}"), ["Feed.pdf", "Drive 1_2.pdf", "=A2_1.pdf", "1.pdf"]);
    // Below the folders of the page tree.
    assert_eq!(named(true, "Lot {prop:lot}/{sheet}")[..2], ["=A1/+CAB1/Lot 7/1.pdf", "=A1/+CAB2/Lot 7/2.pdf"]);
    // Nothing leads out of the archive.
    assert_eq!(named(false, "../{sheet}")[0], "1.pdf");
    let run = |pattern| zip(&prj, &[0], "pdf", Naming { folders: false, pattern }, |_| Ok(Vec::new()));
    assert!(run("{page.name} {prop:lot}").is_ok());
    for unknown in ["{page.nam}", "{prop:page.nam}"] {
        assert!(run(unknown).unwrap_err().contains(unknown), "{unknown}");
    }
}

#[test]
fn many_pages_of_one_name_are_numbered_at_once() {
    let mut prj = project(&["="], &PAGES[..1]);
    prj.info.name = "Pump".into();
    prj.pages = vec![prj.pages[0].clone(); 5000].into();
    let start = std::time::Instant::now();
    let names = names(&prj, &(0..5000).collect::<Vec<_>>(), "pdf", Naming { folders: false, pattern: "{project}" });
    assert!(start.elapsed() < openecraft_base::timing::limit(std::time::Duration::from_secs(1)), "{:?}", start.elapsed());
    assert_eq!((names[0].as_str(), names[4999].as_str()), ("Pump.pdf", "Pump (5000).pdf"));
}

#[test]
fn a_file_is_named_after_the_columns_of_its_page() {
    let mut prj = project(&["="], &PAGES);
    let mut frame = openecraft_core::frame::of_page(&prj, 0);
    (frame.name, frame.column_numbering) = ("Counted on".into(), openecraft_core::frame::ColumnNumbering::Project);
    for page in &mut prj.pages {
        (page.kind, page.frame) = (openecraft_core::model::PageKind::Schematic, frame.name.clone());
    }
    openecraft_core::frame::set(&mut prj, frame).unwrap();
    let pattern = "{frame.column.first}-{frame.column.last}";
    let named = || names(&prj, &[0, 1, 2, 3], "pdf", Naming { folders: false, pattern });
    let each = named();
    assert_eq!(each.iter().collect::<HashSet<_>>().len(), 4, "{each:?}");
    assert_eq!(frame::with_column_offsets(&prj, named), each);
}

#[test]
fn a_page_type_is_a_folder_with_its_name() {
    let mut prj = project(&["page_type"], &PAGES);
    for page in prj.pages.iter_mut() {
        page.kind = openecraft_core::model::PageKind::Schematic;
    }
    // The type says nothing of the structure, which stays in the name.
    assert_eq!(named(&prj, true)[0], "Schematic/=A1+CAB1_1.dxf");
    prj.structures.page_tree = vec!["=".into(), "+".into(), "page_type".into()];
    assert_eq!(named(&prj, true)[0], "=A1/+CAB1/Schematic/1.dxf");
}
