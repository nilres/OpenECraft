use super::*;
use crate::model::{Page, PageKind, TextItem};
use crate::store::layout::ProjectFolder;
use openecraft_parts::{LinkKind, PartLink};

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("openecraft-collected-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn project(links: &[&str]) -> Project {
    let mut prj = Project { pages: Default::default(), ..Default::default() };
    let mut page = Page::new(1, "1", "", PageKind::Schematic);
    page.texts.extend(links.iter().map(|link| TextItem { text: "See".into(), link: link.to_string(), ..Default::default() }));
    prj.pages.push(page);
    prj
}

fn state(found: &[Found], link: &str) -> State {
    found.iter().find(|f| f.link == link).unwrap_or_else(|| panic!("{link}: {found:?}")).state
}

#[test]
fn a_link_is_a_file_or_an_address() {
    for (link, path) in [
        ("docs/manual.pdf", "docs/manual.pdf"),
        (r" ..\plans\a b.dwg ", r"..\plans\a b.dwg"),
        (r"C:\docs\x.pdf", r"C:\docs\x.pdf"),
        (r"\\server\share\x.pdf", r"\\server\share\x.pdf"),
        ("file:///C:/a%20b.pdf", "C:/a b.pdf"),
        ("file:///srv/x.pdf", "/srv/x.pdf"),
        ("file://localhost/srv/x.pdf", "/srv/x.pdf"),
        ("file://server/share/x.pdf", "//server/share/x.pdf"),
    ] {
        assert_eq!(file_of(link).as_deref(), Some(path), "{link}");
    }
    for link in ["", "https://example.com/a.pdf", "www.example.com/a.pdf", "mailto:a@example.com", "document:a.pdf", "see sheet 3", "1.5", "docs/", "javascript:a.b", "https://x/{order_number}.pdf", "a\nb.pdf", r"\\?\C:\a.pdf"] {
        assert_eq!(file_of(link), None, "{link}");
    }
}

#[test]
fn links_of_texts_properties_and_parts_are_changed_together() {
    let mut prj = project(&["a.pdf", "b.pdf", "a.pdf", "https://example.com"]);
    prj.pages.push(Page::new(2, "2", "", PageKind::Schematic));
    let id = properties::def(&prj, "device.datasheet").unwrap().id;
    prj.property_rows.set(17, id, 0, Some(PropValue::Text("a.pdf".into())));
    prj.parts.push(crate::model::Part { number: "P1".into(), datasheet: "a.pdf".into(), links: vec![PartLink::new(LinkKind::Manual, "c.pdf")], ..Default::default() });
    let found = links(&prj);
    assert_eq!(found.iter().map(|(l, p)| (l.as_str(), p.len())).collect::<Vec<_>>(), [("a.pdf", 3), ("b.pdf", 1), ("c.pdf", 1)]);
    let before = prj.clone();
    // Two files of one name, and one content twice.
    let files = vec![("a.pdf".to_string(), Document::new("x.pdf", b"A")), ("b.pdf".to_string(), Document::new("x.pdf", b"B")), ("c.pdf".to_string(), Document::new("other.pdf", b"A"))];
    let done = embed(&mut prj, files).unwrap();
    assert_eq!(done.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["x.pdf", "x (2).pdf", "x.pdf"]);
    assert_eq!(prj.collected_files.len(), 2);
    assert_eq!(prj.pages[0].texts.iter().map(|t| t.link.as_str()).collect::<Vec<_>>(), ["document:x.pdf", "document:x (2).pdf", "document:x.pdf", "https://example.com"]);
    assert_eq!(prj.property_rows.get(17, id, 0), Some(&PropValue::Text("document:x.pdf".into())));
    assert_eq!((prj.parts[0].datasheet.as_str(), prj.parts[0].links[0].url.as_str()), ("document:x.pdf", "document:x.pdf"));
    assert_eq!(resolve(&prj, "document:x (2).pdf").unwrap().bytes().unwrap(), b"B");
    assert!(resolve(&prj, "x.pdf").is_none() && resolve(&prj, "document:y.pdf").is_none() && links(&prj).is_empty());
    assert_eq!(uses(&prj, "x.pdf").len(), 3);
    // A link written by hand counts too, however the scheme is written.
    let mut by_hand = project(&["Document:x.pdf"]);
    by_hand.collected_files = prj.collected_files.clone();
    assert_eq!(uses(&by_hand, "x.pdf").len(), 1);
    assert!(remove(&mut by_hand, "x.pdf").is_err());
    assert!(remove(&mut prj, "x.pdf").is_err());
    // A released page is not changed.
    let mut released = before.clone();
    released.pages[0].locked = true;
    let locked = released.clone();
    assert!(embed(&mut released, vec![("a.pdf".into(), Document::new("a.pdf", b"A"))]).is_err() && released == locked);
    embed(&mut released, vec![("c.pdf".into(), Document::new("c.pdf", b"C"))]).unwrap();
    // One wrong file changes nothing.
    let mut again = before.clone();
    assert!(embed(&mut again, vec![("a.pdf".into(), Document::new("a.pdf", b"A")), ("z.pdf".into(), Document::new("z.pdf", b"Z"))]).is_err());
    assert!(again == before);
}

#[test]
fn only_files_of_the_project_folder_are_taken_unnamed() {
    let dir = temp_dir("scan");
    let folder = dir.join("plant");
    std::fs::create_dir_all(folder.join(".git")).unwrap();
    std::fs::write(folder.join("in.pdf"), "in").unwrap();
    std::fs::write(folder.join(".git/config.txt"), "token").unwrap();
    std::fs::write(dir.join("out.pdf"), "out").unwrap();
    std::fs::File::create(folder.join("large.pdf")).unwrap().set_len(LARGE + 1).unwrap();
    let prj = project(&["in.pdf", "../out.pdf", ".git/config.txt", "large.pdf", "gone.pdf", "//server/share/a.pdf"]);
    let file = folder.join("plant.oecproj");
    let found = scan(&prj, Some(&file), true, None);
    let states = [("in.pdf", State::Inside), ("../out.pdf", State::Outside), (".git/config.txt", State::Outside), ("large.pdf", State::Inside), ("gone.pdf", State::Missing), ("//server/share/a.pdf", State::Network)];
    for (link, expected) in states {
        assert_eq!(state(&found, link), expected, "{link}");
    }
    let names = |named: &[&str]| choose(&found, named).map(|c| c.iter().map(|f| f.link.clone()).collect::<Vec<_>>());
    assert_eq!(names(&[]).unwrap(), ["in.pdf"]);
    assert_eq!(names(&["../out.pdf", "large.pdf"]).unwrap(), ["../out.pdf", "in.pdf", "large.pdf"]);
    assert!(names(&["other.pdf"]).is_err());
    let inside = found.iter().find(|f| f.link == "in.pdf").unwrap();
    assert_eq!(read(inside, 2).unwrap(), Document::new("in.pdf", b"in"));
    assert!(read(inside, 1).is_err_and(|e| e.contains("in.pdf")), "larger than allowed");
    // The folder a project file lies in holds other things too: nothing there is the project's own.
    assert_eq!(state(&scan(&prj, Some(&folder.join("plant.oec")), false, None), "in.pdf"), State::Outside);
    // A project never saved has no folder.
    assert_eq!(state(&scan(&prj, None, false, None), "in.pdf"), State::Missing);
    // What the caller may not use is not looked at, there or not.
    let within = |p: &Path| p.starts_with(&folder) || std::fs::canonicalize(&folder).is_ok_and(|f| p.starts_with(f));
    let limited = scan(&prj, Some(&file), true, Some(&within));
    assert_eq!((state(&limited, "in.pdf"), state(&limited, "../out.pdf"), state(&limited, "//server/share/a.pdf")), (State::Inside, State::Refused, State::Refused));
    assert!(choose(&limited, &["../out.pdf"]).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn a_symbolic_link_out_of_the_folder_is_outside() {
    let dir = temp_dir("symlink");
    let folder = dir.join("plant");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(dir.join("out.pdf"), "out").unwrap();
    std::os::unix::fs::symlink(dir.join("out.pdf"), folder.join("in.pdf")).unwrap();
    let found = scan(&project(&["in.pdf"]), Some(&folder.join("plant.oecproj")), true, None);
    assert_eq!(state(&found, "in.pdf"), State::Outside);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A folder, its archive, the split form and one file hold the collected files, and a save keeps them.
#[test]
fn collected_files_are_stored_with_the_project() {
    let dir = temp_dir("store");
    let mut prj = project(&["a.pdf"]);
    embed(&mut prj, vec![("a.pdf".into(), Document::new("a.pdf", b"%PDF-1.7"))]).unwrap();
    let path = |dir: &Path| dir.join("documents").join(&crate::storage::embedded_path("pdf", b"%PDF-1.7").1["files/".len()..]);
    let folder = ProjectFolder::create(&dir.join("plant"), &prj).unwrap();
    assert_eq!(std::fs::read(path(&dir.join("plant"))).unwrap(), b"%PDF-1.7");
    for _ in 0..2 {
        let loaded = folder.load().unwrap().project;
        assert_eq!(resolve(&loaded, "document:a.pdf").unwrap().bytes().unwrap(), b"%PDF-1.7");
        folder.save(&loaded).unwrap();
        assert!(path(&dir.join("plant")).is_file());
    }
    let archived = folder.archive_with(&prj, &Default::default(), Vec::new()).unwrap();
    assert_eq!(crate::archive::restore(&archived).unwrap().0.collected_files, prj.collected_files);
    let (split, _) = crate::storage::join(&crate::storage::split(&prj).unwrap()).unwrap();
    assert_eq!(split.collected_files, prj.collected_files);
    let one: Project = serde_json::from_str(&prj.checked_json().unwrap()).unwrap();
    assert_eq!(one.collected_files, prj.collected_files);
    assert_eq!(crate::project_copy::copy(&prj, crate::project_copy::Scope::Full).collected_files, prj.collected_files);
    // The file goes with the last link and the list.
    let mut without = prj.clone();
    without.pages[0].texts.clear();
    remove(&mut without, "a.pdf").unwrap();
    folder.save(&without).unwrap();
    assert!(!path(&dir.join("plant")).exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_link_to_a_path_or_to_a_file_the_project_lacks_is_missing() {
    let mut prj = project(&["a.pdf", "document:x.pdf", "document:y.pdf", "https://example.com"]);
    prj.collected_files.push(Document::new("x.pdf", b"X"));
    assert_eq!(missing(&prj), ["a.pdf", "document:y.pdf"]);
}
