//! A session on a project folder as a working copy (`openecraft_core::working_copy`). A
//! test binary of its own: the record of the computer is put in place for the process.

use openecraft_core::model::{Page, PageKind, Project};
use openecraft_core::objectid::{client_of, counter_of};
use openecraft_core::sample::demo_project;
use openecraft_core::store::{layout, ProjectFolder};
use openecraft_core::working_copy::{self, Computer};
use openecraft_session::session::Session;
use std::sync::{Arc, Mutex};

fn open(manifest: &std::path::Path) -> Session {
    let mut s = Session::new(Project::default(), None);
    let loaded = ProjectFolder::open(manifest).unwrap().load().unwrap();
    s.replace(loaded.project, Some(manifest.display().to_string()), None);
    s
}

#[test]
fn a_session_registers_its_client_number_with_the_first_write_and_keeps_its_counter_before() {
    let dir = std::env::temp_dir().join(format!("openecraft-session-working-copy-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    ProjectFolder::create(&dir.join("plant"), &demo_project()).unwrap();
    let manifest = std::fs::read_dir(dir.join("plant")).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap();
    let written: Arc<Mutex<Option<Computer>>> = Arc::default();
    let record = written.clone();
    working_copy::install(Computer::new(|| 7), Box::new(move |c| *record.lock().unwrap() = Some(c.clone())));

    let mut s = open(&manifest);
    let client = s.prj.client;
    let file = dir.join("plant/data/clients").join(format!("{client}.json"));
    assert_ne!(client, 0);
    assert!(!file.exists() && written.lock().unwrap().is_none(), "opening writes nothing");
    assert!(!s.dirty(), "opening changes nothing");
    // The first change takes the client file along, and the record is written before.
    let id = s.prj.legacy_mut().new_id();
    s.prj.legacy_mut().pages.push(Page::new(id, "9", "New", PageKind::Schematic));
    s.commit(true);
    assert!(!s.dirty());
    assert_eq!(client_of(id), client);
    assert!(std::fs::read_to_string(&file).unwrap().contains(&format!("\"number\":{client}")));
    let key = layout::project_key(&manifest).unwrap();
    assert_eq!(written.lock().unwrap().as_ref().map(|c| c.next(&key, client)), Some(counter_of(id) + 1));
    // The next session on the folder is the same client and goes on after that id.
    let mut again = open(&manifest);
    assert_eq!(again.prj.client, client);
    assert_eq!(again.prj.legacy_mut().new_id(), id + 1);
    let _ = std::fs::remove_dir_all(&dir);
}
