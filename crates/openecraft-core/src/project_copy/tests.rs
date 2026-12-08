use super::*;
use crate::model::{Page, ReportKind};
use crate::sample::demo_project;

/// The demo project with a report page, a drilling pattern and a model view added.
fn project() -> Project {
    let mut prj = demo_project();
    for (name, kind) in [("90", PageKind::Report(ReportKind::BillOfMaterials.into())), ("91", PageKind::Drilling(1)), ("92", PageKind::Model(1))] {
        let id = prj.new_id();
        prj.pages.push(Page::new(id, name, "", kind));
    }
    prj.info.properties.insert("customer".into(), "ACME".into());
    prj
}

fn opts() -> archive::ArchiveOptions {
    archive::ArchiveOptions { date: "2026-12-08".into(), ..Default::default() }
}

fn kinds(prj: &Project) -> Vec<PageKind> {
    prj.pages.iter().map(|p| p.kind).collect()
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("openecraft-copy-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn the_four_scopes_hold_only_what_they_take() {
    let prj = project();
    assert_eq!(copy(&prj, Scope::Full), prj);

    let without = copy(&prj, Scope::WithoutReports);
    assert!(!kinds(&without).iter().any(|k| matches!(k, PageKind::Report(_))));
    assert_eq!(without.pages.len(), prj.pages.len() - prj.pages.iter().filter(|p| matches!(p.kind, PageKind::Report(_))).count());
    assert!(kinds(&without).contains(&PageKind::Drilling(1)) && kinds(&without).contains(&PageKind::Model(1)));
    assert_eq!((without.devices.len(), without.cables.len()), (prj.devices.len(), prj.cables.len()));

    let interactive = copy(&prj, Scope::InteractivePages);
    assert!(interactive.pages.iter().all(|p| is_interactive(p.kind)));
    assert_eq!(interactive.pages.len(), prj.pages.iter().filter(|p| is_interactive(p.kind)).count());
    assert!(interactive.pages.iter().any(|p| !p.symbols.is_empty()));
    assert_eq!(interactive.devices.len(), prj.devices.len());

    let header = copy(&prj, Scope::HeaderOnly);
    assert_eq!(header.pages.len(), 1, "every project has a page");
    assert!(header.pages[0].symbols.is_empty() && header.pages[0].wires.is_empty());
    assert!(header.devices.is_empty() && header.cables.is_empty() && header.sections.is_empty() && header.layout == Default::default());
    assert_eq!(header.info, prj.info);
    assert_eq!((&header.forms, &header.potentials, &header.structures, &header.parts), (&prj.forms, &prj.potentials, &prj.structures, &prj.parts));
    assert!(!prj.devices.is_empty() && !prj.cables.is_empty());
}

#[test]
fn a_copy_without_any_page_left_has_an_empty_one() {
    let mut prj = Project::new_default();
    prj.pages[0].kind = PageKind::Report(ReportKind::DeviceList.into());
    let c = copy(&prj, Scope::WithoutReports);
    assert_eq!(kinds(&c), vec![PageKind::Schematic]);
}

#[test]
fn scopes_have_keys_titles_and_tips() {
    for s in Scope::ALL {
        assert_eq!(Scope::parse(s.key()), Ok(s));
        assert!(!s.title().is_empty() && !s.tip().is_empty());
    }
    assert_eq!(Scope::parse(" Header "), Ok(Scope::HeaderOnly));
    assert!(Scope::parse("pages").unwrap_err().contains("pages"));
}

#[test]
fn copies_go_into_a_folder_stored_as_the_original() {
    let dir = temp_dir("files");
    let to = dir.join("copies");
    std::fs::create_dir_all(&to).unwrap();
    let prj = project();
    let file = dir.join("plant.oec");
    std::fs::write(&file, prj.to_json()).unwrap();

    let same = copy_into(&file, &to, Scope::Full, None, &opts(), &[]).unwrap();
    assert_eq!(same, to.join("plant.oec"));
    assert_eq!(projects::read_path(&same).unwrap().0.info.name, prj.info.name);
    let again = copy_into(&file, &to, Scope::Full, None, &opts(), &[]).unwrap_err();
    assert!(again.contains("plant.oec"), "{again}");

    let header = copy_into(&file, &to, Scope::HeaderOnly, Some("Line 2"), &opts(), &[]).unwrap();
    assert_eq!(header, to.join("Line 2.oec"));
    let read = projects::read_path(&header).unwrap().0;
    assert_eq!((read.info.name.as_str(), read.pages.len(), read.devices.len()), ("Line 2", 1, 0));

    // A project folder becomes a folder of its own.
    let manifest = dir.join("Folder").join("Folder.oecproj");
    crate::store::ProjectFolderStore::create(&manifest, &prj).unwrap();
    let folder = copy_into(&manifest, &to, Scope::WithoutReports, Some("Line 3"), &opts(), &[]).unwrap();
    assert_eq!(folder, to.join("Line 3").join("Line 3.oecproj"));
    let read = projects::read_path(&folder).unwrap().0;
    assert_eq!(read.info.name, "Line 3");
    assert!(!kinds(&read).iter().any(|k| matches!(k, PageKind::Report(_))));
    let twice = copy_into(&manifest, &to, Scope::Full, Some("Line 3"), &opts(), &[]);
    assert!(twice.is_err());

    // A name with forbidden characters is refused before anything is read or written.
    let bad = copy_into(&file, &to, Scope::Full, Some("A/B:C"), &opts(), &[]).unwrap_err();
    assert!(bad.contains("/ :"), "{bad}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_copy_that_leaves_pages_out_of_a_subproject_cannot_be_inserted() {
    let mut main = project();
    let (first, report) = (main.pages[0].id, main.pages.iter().find(|p| p.name == "90").unwrap().id);
    let sub = crate::subproject::extract(&mut main, "Cabinet A", "", &[first, report], "2026-12-08").unwrap();
    assert!(copy(&sub, Scope::Full).subprojects.parent.is_some());
    for scope in [Scope::WithoutReports, Scope::InteractivePages, Scope::HeaderOnly] {
        let reduced = copy(&sub, scope);
        assert!(reduced.subprojects.parent.is_none(), "{scope:?}");
        let mut into = main.clone();
        assert!(crate::subproject::insert(&mut into, &reduced, "2026-12-09").is_err(), "{scope:?}");
        assert!(into.pages.iter().any(|p| p.id == first) && into.pages.iter().any(|p| p.id == report), "{scope:?}: the pages taken out stay");
    }
}

#[test]
fn the_copy_of_an_archive_keeps_its_comment_and_date() {
    let dir = temp_dir("archive");
    let file = dir.join("plant.oecz");
    let original = archive::ArchiveOptions { comment: "As built".into(), date: "2026-03-01".into(), ..Default::default() };
    std::fs::write(&file, archive::archive_with(&project(), &original, Vec::new())).unwrap();
    let copied = copy_into(&file, &dir.join("copies"), Scope::WithoutReports, None, &opts(), &[]).unwrap();
    let manifest = archive::manifest(&std::fs::read(&copied).unwrap()).unwrap();
    assert_eq!((manifest.comment.as_str(), manifest.archived.as_str()), ("As built", "2026-03-01"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_copy_made_in_memory_is_written_beside_the_others_without_writing_over_one() {
    let dir = temp_dir("memory");
    let mut prj = project();
    prj.info.name = "Line 1/2".into();
    // Without a name the file is named after the original; its name may hold any character.
    let src = dir.join(format!("{}.oecproj", projects::file_stem(&prj.info.name)));
    let first = write_copy(copy(&prj, Scope::InteractivePages), &src, &dir, None, &opts(), &[]).unwrap();
    assert_eq!(first, dir.join("Line 1_2").join("Line 1_2.oecproj"));
    assert_eq!(projects::read_path(&first).unwrap().0.info.name, "Line 1/2");
    // A folder holding files already is not written into, though no copy is in it.
    std::fs::create_dir_all(dir.join("Line 3")).unwrap();
    std::fs::write(dir.join("Line 3").join("notes.txt"), "x").unwrap();
    let err = write_copy(copy(&prj, Scope::Full), &src, &dir, Some("Line 3"), &opts(), &[]).unwrap_err();
    assert!(err.contains("Line 3"), "{err}");
    assert!(write_copy(copy(&prj, Scope::Full), &src, &dir, Some("Line 1/3"), &opts(), &[]).unwrap_err().contains('/'));
    let _ = std::fs::remove_dir_all(&dir);
}
