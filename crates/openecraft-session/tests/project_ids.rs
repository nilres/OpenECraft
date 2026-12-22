//! Project IDs of a session (roadmap 3.18): Save as makes a project of its own, a folder
//! copied by hand is told and can get an ID of its own. A test binary of its own: the
//! record of the computer is put in place for the process.

use openecraft_core::model::{Page, PageKind, Project};
use openecraft_core::objectid::client_of;
use openecraft_core::sample::demo_project;
use openecraft_core::store::{layout, ProjectFolder, ProjectFolderStore};
use openecraft_core::working_copy::{self, Computer, Store};
use openecraft_session::session::Session;
use std::path::{Path, PathBuf};

fn install() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    // A record that is kept (in memory): a working copy registers its number.
    ONCE.call_once(|| working_copy::install(Computer::new(|| 11), Some(Store { read: Box::new(|| None), write: Box::new(|_| Ok(())) })));
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("openecraft-session-ids-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn manifest_in(dir: &Path) -> PathBuf {
    std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap()
}

fn open(manifest: &Path) -> Session {
    let mut s = Session::new(Project::default(), None);
    let loaded = ProjectFolder::open(manifest).unwrap().load().unwrap();
    s.replace(loaded.project, Some(manifest.display().to_string()), None);
    s
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &to.join(entry.file_name()));
        } else {
            std::fs::copy(entry.path(), to.join(entry.file_name())).unwrap();
        }
    }
}

/// Adds a schematic page as one step of typed ops (the ops of what a copy changed); gives its id.
fn add_page(s: &mut Session) -> u64 {
    let mut id = 0;
    s.edit_typed(openecraft_core::engine::Origin::Editor, "add_page", |p| {
        let mut next = p.clone();
        id = next.new_id();
        next.pages.push(Page::new(id, "9", "New", PageKind::Schematic));
        Ok(openecraft_core::engine::diff(p, &next))
    })
    .unwrap();
    id
}

#[test]
fn save_as_goes_on_as_a_project_of_its_own() {
    install();
    let dir = temp_dir("save-as");
    ProjectFolder::create(&dir.join("plant"), &demo_project()).unwrap();
    let mut s = open(&manifest_in(&dir.join("plant")));
    let source = s.prj.client;
    add_page(&mut s);
    let (before, guid) = (s.prj.info.id.clone(), s.prj.guid(7));
    // Save as: the project takes an ID of its own, the folder is written, then the
    // project becomes a working copy of it (as the editor does).
    let path = dir.join("copy/Copy.oecproj");
    assert_eq!(s.id_for_save(&path.display().to_string()), before);
    ProjectFolderStore::save_to(&path, &s.prj, None).unwrap();
    s.file_name = Some(path.display().to_string());
    s.work_on_copy();
    s.attach_store();
    assert_ne!(s.prj.client, source, "a number of its own under the new ID");
    assert_eq!(s.copy_of(), None, "a new ID is no copy");
    assert_eq!(client_of(add_page(&mut s)), s.prj.client);
    // One ID for the folder and its exchange GUIDs, another than the original's.
    assert_ne!(s.prj.info.id, before);
    assert_ne!(s.prj.guid(7), guid);
    assert_eq!(layout::project_key(&path).as_deref(), Some(s.prj.info.id.as_str()));
    assert_eq!(open(&path).prj.guid(7), s.prj.guid(7));
    // Saved again in place: the ID stays.
    let id = s.prj.info.id.clone();
    s.id_for_save(&path.display().to_string());
    assert_eq!(s.prj.info.id, id);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_copy_made_by_hand_is_told_and_gets_an_id_of_its_own() {
    install();
    let dir = temp_dir("copy");
    ProjectFolder::create(&dir.join("plant"), &demo_project()).unwrap();
    let original = manifest_in(&dir.join("plant"));
    let first = open(&original);
    assert_eq!(first.copy_of(), None);
    copy_dir(&dir.join("plant"), &dir.join("copy"));
    let copy = manifest_in(&dir.join("copy"));
    let mut s = open(&copy);
    assert_eq!(s.copy_of(), Some(openecraft_core::fsys::display_path(&std::fs::canonicalize(&original).unwrap())));
    assert_eq!(s.prj.client, first.prj.client, "the same project until it gets an ID of its own");
    let pages = s.prj.pages.len();
    assert_eq!(s.prj.guid(7), first.prj.guid(7), "a copy kept as the project writes its GUIDs");
    let id = s.new_project_id().unwrap();
    assert_eq!(s.copy_of(), None);
    assert_eq!(s.prj.info.id, id, "the GUIDs follow the new ID");
    assert_ne!(s.prj.guid(7), first.prj.guid(7));
    assert_eq!(layout::project_key(&copy), Some(id));
    assert_ne!(s.prj.client, first.prj.client, "a number registered with the new ID");
    assert_eq!(s.prj.pages.len(), pages, "the project stays as it is");
    assert!(!s.dirty());
    // The number is written with the first change (by its fold), the folder opens as itself.
    add_page(&mut s);
    s.fold_now();
    assert!(dir.join("copy/data/clients").join(format!("{}.json", s.prj.client)).is_file());
    assert_eq!(open(&copy).copy_of(), None);
    assert_eq!(open(&original).copy_of(), None);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_copy_that_keeps_its_id_is_no_longer_told() {
    install();
    let dir = temp_dir("keep");
    ProjectFolder::create(&dir.join("plant"), &demo_project()).unwrap();
    open(&manifest_in(&dir.join("plant")));
    copy_dir(&dir.join("plant"), &dir.join("copy"));
    let copy = manifest_in(&dir.join("copy"));
    let mut s = open(&copy);
    assert!(s.copy_of().is_some());
    assert!(s.keep_project_id());
    assert!(!s.keep_project_id(), "told no more: nothing left to keep");
    assert_eq!(s.copy_of(), None);
    assert_eq!(open(&copy).copy_of(), None);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_closed_notice_stays_closed_for_the_folder_and_a_project_file_tells_none() {
    install();
    let dir = temp_dir("dismiss");
    ProjectFolder::create(&dir.join("plant"), &demo_project()).unwrap();
    open(&manifest_in(&dir.join("plant")));
    copy_dir(&dir.join("plant"), &dir.join("copy"));
    let copy = manifest_in(&dir.join("copy"));
    let mut s = open(&copy);
    let shown = s.copy_of().unwrap();
    assert!(!shown.starts_with(r"\\?\"), "{shown}");
    s.dismiss_copy();
    assert_eq!(s.copy_of(), None);
    // A save in place and a reload of the same folder do not bring it back.
    s.work_on_copy();
    assert_eq!(s.copy_of(), None);
    let loaded = ProjectFolder::open(&copy).unwrap().load().unwrap();
    s.replace(loaded.project, Some(copy.display().to_string()), None);
    assert_eq!(s.copy_of(), None);
    // Another session (the next start) tells it again.
    assert!(open(&copy).copy_of().is_some());
    // Saved as a project file: no folder, no notice.
    let mut s = open(&copy);
    s.file_name = Some(dir.join("plant.oec").display().to_string());
    s.work_on_copy();
    assert_eq!(s.copy_of(), None);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_folder_and_its_project_have_one_id() {
    install();
    let dir = temp_dir("one-id");
    let mut prj = demo_project();
    prj.info.id = "project".into();
    ProjectFolder::create(&dir.join("plant"), &prj).unwrap();
    let manifest = manifest_in(&dir.join("plant"));
    assert_eq!(layout::project_key(&manifest).as_deref(), Some("project"), "the folder takes the project's ID");
    // A folder of an older version has an ID of its own in its manifest: the project keeps
    // its own ID, and the GUIDs of exchange files written before stay.
    let text = std::fs::read_to_string(&manifest).unwrap().replace("\"id\": \"project\"", "\"id\": \"folder\"");
    std::fs::write(&manifest, text).unwrap();
    assert_eq!(layout::project_key(&manifest).as_deref(), Some("folder"));
    let old = open(&manifest);
    assert_eq!(old.prj.info.id, "project");
    assert_eq!(old.prj.guid(7), prj.guid(7));
    // A project without an ID stays without one in its folder (as a project file of an
    // older version does) until it is saved as another file.
    ProjectFolder::create(&dir.join("new"), &Project::default()).unwrap();
    let new = manifest_in(&dir.join("new"));
    let mut s = open(&new);
    assert_eq!(s.prj.info.id, "");
    s.id_for_save(&new.display().to_string());
    assert_eq!(s.prj.info.id, "", "saved in place");
    // Saved for the first time, a project without an ID gets one.
    s = Session::new(Project::default(), None);
    assert!(!s.dirty());
    assert_eq!(s.id_for_save("plant.oec"), "");
    assert!(!s.prj.info.id.is_empty());
    assert!(!s.dirty(), "a new ID is no change to save");
    let _ = std::fs::remove_dir_all(&dir);
}
