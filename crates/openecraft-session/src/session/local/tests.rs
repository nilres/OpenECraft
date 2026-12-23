use super::*;
use crate::session::FoldTimes;
use openecraft_core::engine::object::{PropRef, Value};
use openecraft_core::engine::{ClientId, Op, Origin, Txn, TypedOp, PROJECT};
use openecraft_core::model::Project;
use openecraft_core::sample::demo_project;
use openecraft_core::store::local::{Answer, Client, Join, Request};
use openecraft_core::store::{layout, ProjectFolder};
use std::path::PathBuf;

fn project_folder(tag: &str) -> (PathBuf, PathBuf) {
    let dir = std::env::temp_dir().join(format!("openecraft-session-local-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    ProjectFolder::create(&dir.join("plant"), &demo_project()).unwrap();
    let manifest = std::fs::read_dir(dir.join("plant")).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap();
    (dir, manifest)
}

/// The project of a folder with the fold times of the editor (the files wait for a fold).
fn open_folder(manifest: &Path) -> Session {
    let mut s = Session::new(Project::default(), None);
    let loaded = ProjectFolder::open(manifest).unwrap().load().unwrap();
    s.replace(loaded.project, Some(manifest.display().to_string()), None);
    s.set_fold_times(FoldTimes { idle: std::time::Duration::from_secs(3600), longest: std::time::Duration::from_secs(3600) });
    s
}

fn stored_page_name(manifest: &Path) -> String {
    ProjectFolder::open(manifest).unwrap().load().unwrap().project.pages[0].name.clone()
}

fn rename_page(prj: &Project, before: &str, after: &str) -> Txn {
    let op = TypedOp::SetProp { object: prj.pages[0].id, page: PROJECT, prop: PropRef::PageName, before: Value::Text(before.into()), after: Value::Text(after.into()) };
    Txn::new(ClientId(u64::from(prj.client)), Origin::Cli, "rename_page", 0, vec![Op::Typed(op)])
}

/// Sends `request` from another thread, as another program would, and answers it in this one.
fn ask(s: &mut Session, request: Request) -> Answer {
    let dir = PathBuf::from(s.stored_at.as_deref().unwrap().parent().unwrap());
    let asking = std::thread::spawn(move || {
        let Ok(Join::Joined(client)) = Client::join(&openecraft_core::fsys::Native, &dir) else { panic!("joins the host") };
        match request {
            Request::Fold => client.fold().map(|seq| Answer::Folded { seq }),
            Request::Apply(txn) => client.apply(&txn).map(|seq| Answer::Applied { seq }),
        }
        .unwrap_or_else(|e| Answer::Refused(e.to_string()))
    });
    while !asking.is_finished() {
        s.serve_clients(true);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    asking.join().unwrap()
}

#[test]
fn a_transaction_of_another_program_is_a_step_and_a_line_of_the_hosts_journal() {
    let (_dir, manifest) = project_folder("apply");
    let mut s = open_folder(&manifest);
    assert!(s.is_host());
    let name = s.prj.pages[0].name.clone();
    let txn = rename_page(&s.prj, &name, "From the command line");
    let Answer::Applied { seq } = ask(&mut s, Request::Apply(txn.clone())) else { panic!("applied") };
    assert_eq!(s.prj.pages[0].name, "From the command line", "the editor shows it at once");
    let segments = openecraft_core::store::journal::segments(&openecraft_core::fsys::Native, manifest.parent().unwrap()).unwrap();
    let lines: Vec<_> = segments.segments.iter().flat_map(|s| &s.lines).collect();
    assert!(lines.len() == 1 && lines[0].seq == seq && lines[0].command == "rename_page", "one journal, on the disk before the answer: {lines:?}");
    assert_eq!(stored_page_name(&manifest), name, "the files wait for the fold");
    // The same transaction again: its old value is gone, refused whole.
    let Answer::Refused(why) = ask(&mut s, Request::Apply(txn)) else { panic!("refused") };
    assert!(!why.is_empty());
    // It is a step of the editor's history like its own.
    s.undo();
    assert_eq!(s.prj.pages[0].name, name);
}

/// Lines of the host and of a run share the journal and the client number: an undo of the run
/// takes back the run's step after a reopen too, not the last one of the host.
#[test]
fn an_undo_of_another_program_leaves_the_hosts_steps_undoable_after_a_reopen() {
    let (_dir, manifest) = project_folder("undo-reopened");
    let mut s = open_folder(&manifest);
    let (page, name, creator) = (s.prj.pages[0].name.clone(), s.prj.info.name.clone(), s.prj.info.creator.clone());
    s.edit(Origin::Editor, "rename", |p| p.info.name = "First".into());
    let txn = rename_page(&s.prj, &page, "From the command line");
    let Answer::Applied { .. } = ask(&mut s, Request::Apply(txn.clone())) else { panic!("applied") };
    s.edit(Origin::Editor, "rename", |p| p.info.creator = "Second".into());
    let Answer::Applied { .. } = ask(&mut s, Request::Apply(Txn { command: "undo".into(), ..txn.inverse() })) else { panic!("applied") };
    drop(s);
    let mut s = open_folder(&manifest);
    assert_eq!((s.prj.pages[0].name.as_str(), s.prj.info.creator.as_str()), (page.as_str(), "Second"));
    s.undo();
    assert_eq!((s.prj.info.name.as_str(), s.prj.info.creator.as_str()), ("First", creator.as_str()));
    s.undo();
    assert_eq!((s.prj.pages[0].name.as_str(), s.prj.info.name.as_str()), (page.as_str(), name.as_str()));
}

#[test]
fn another_program_reads_the_files_after_the_fold_it_asked_for() {
    let (_dir, manifest) = project_folder("fold");
    let mut s = open_folder(&manifest);
    let name = s.prj.pages[0].name.clone();
    s.edit(Origin::Editor, "rename", |p| p.pages[0].name = "Edited".into());
    assert_eq!(stored_page_name(&manifest), name);
    let Answer::Folded { seq } = ask(&mut s, Request::Fold) else { panic!("folded") };
    assert!(seq >= 1);
    assert_eq!(stored_page_name(&manifest), "Edited");
}

#[test]
fn requests_wait_while_an_edit_is_open() {
    let (_dir, manifest) = project_folder("busy");
    let mut s = open_folder(&manifest);
    let dir = manifest.parent().unwrap().to_path_buf();
    let asking = std::thread::spawn(move || {
        let Ok(Join::Joined(client)) = Client::join(&openecraft_core::fsys::Native, &dir) else { panic!("joins the host") };
        client.fold()
    });
    let start = std::time::Instant::now();
    while s.requests.is_empty() && start.elapsed() < std::time::Duration::from_secs(10) {
        s.serve_clients(false);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(s.requests.len(), 1, "kept for the end of the edit");
    while !asking.is_finished() {
        s.serve_clients(true);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(asking.join().unwrap().is_ok());
}

#[test]
fn a_second_session_on_the_folder_does_not_host_and_the_first_hosts_until_it_closes() {
    let (_dir, manifest) = project_folder("second");
    let first = open_folder(&manifest);
    let second = open_folder(&manifest);
    assert!(first.is_host() && !second.is_host());
    let dir = manifest.parent().unwrap();
    drop(first);
    assert!(!openecraft_core::store::local::is_hosted(&openecraft_core::fsys::Native, dir));
    drop(second);
}

#[test]
fn the_window_going_to_the_background_folds() {
    let (_dir, manifest) = project_folder("suspend");
    let mut s = open_folder(&manifest);
    s.window_focused(true);
    s.edit(Origin::Editor, "rename", |p| p.pages[0].name = "Before the switch".into());
    s.window_focused(true);
    assert_ne!(stored_page_name(&manifest), "Before the switch");
    s.window_focused(false);
    assert_eq!(stored_page_name(&manifest), "Before the switch", "folded when the focus went");
    assert!(!s.dirty());
}

#[test]
fn an_edit_still_open_makes_the_transaction_of_another_program_wait_then_it_is_a_step_of_its_own() {
    let (_dir, manifest) = project_folder("before");
    let mut s = open_folder(&manifest);
    let name = s.prj.pages[0].name.clone();
    // Served from `logic` before the frame committed the user's edit: its ops are open, so the request waits.
    s.prj.test_edit().info.name = "Typed here".into();
    let txn = rename_page(&s.prj, &name, "From the command line");
    let dir = PathBuf::from(s.stored_at.as_deref().unwrap().parent().unwrap());
    let asking = std::thread::spawn(move || {
        let Ok(Join::Joined(client)) = Client::join(&openecraft_core::fsys::Native, &dir) else { panic!("joins the host") };
        client.apply(&txn).map(|seq| Answer::Applied { seq }).unwrap_or_else(|e| Answer::Refused(e.to_string()))
    });
    while !s.has_requests() {
        s.serve_clients(true);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(!s.serve_clients(true), "waits while the edit is open");
    assert_eq!(s.prj.pages[0].name, name);
    // The frame commits the edit; then the transaction is a step of its own.
    s.commit(true);
    while !asking.is_finished() {
        s.serve_clients(true);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let Answer::Applied { .. } = asking.join().unwrap() else { panic!("applied") };
    s.undo();
    assert_eq!((s.prj.pages[0].name.as_str(), s.prj.info.name.as_str()), (name.as_str(), "Typed here"), "the step of the other program alone is taken back");
}

/// A project folder of the file format 8 whose open project came to need the newest one: its
/// fold waits for the user's answer, after Cancel in the question.
fn held_folder(tag: &str) -> (PathBuf, Session) {
    use openecraft_core::model::SymbolInst;
    let dir = std::env::temp_dir().join(format!("openecraft-session-local-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    ProjectFolder::create(&dir.join("plant"), &Project::default()).unwrap();
    let manifest = std::fs::read_dir(dir.join("plant")).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap();
    let mut s = open_folder(&manifest);
    s.prj.test_edit().pages[0].symbols.extend([false, true].map(|auxiliary| SymbolInst { id: 900_001 + u64::from(auxiliary), sym: "coil".into(), tag: "-K1".into(), auxiliary, ..Default::default() }));
    s.commit(true);
    s.fold_committed();
    assert!(s.take_raise() && s.raise.held && s.is_host());
    (manifest, s)
}

#[test]
fn a_fold_that_waits_for_the_answer_about_the_format_is_refused_to_another_program_and_asks_nothing() {
    let (_manifest, mut s) = held_folder("held");
    let Answer::Refused(_) = ask(&mut s, Request::Fold) else { panic!("the files lack the edit") };
    assert!(!s.take_raise(), "asked once, not by the request of another program");
    s.window_focused(true);
    s.window_focused(false);
    assert!(!s.take_raise() && s.raise.held, "nor when the window loses the focus");
    s.fold_now();
    assert!(s.take_raise(), "Save asks again");
}

/// The folder read beside the window for File > Open of the open project, while a step of
/// another program came and was folded.
#[test]
fn the_same_folder_opened_again_has_the_steps_folded_while_it_was_read() {
    let (_dir, manifest) = project_folder("reopened");
    let mut s = open_folder(&manifest);
    let read = ProjectFolder::open(&manifest).unwrap().load().unwrap().project;
    let txn = rename_page(&s.prj, &s.prj.pages[0].name, "From the command line");
    let Answer::Applied { .. } = ask(&mut s, Request::Apply(txn)) else { panic!("applied") };
    let Answer::Folded { .. } = ask(&mut s, Request::Fold) else { panic!("folded") };
    s.replace(read, Some(manifest.display().to_string()), None);
    assert_eq!(s.prj.pages[0].name, "From the command line");
    s.edit(Origin::Editor, "rename", |p| p.info.name = "Later".into());
    drop(s);
    assert_eq!(stored_page_name(&manifest), "From the command line");
}

#[test]
fn discarded_changes_go_but_the_steps_of_other_programs_stay() {
    let (manifest, mut s) = held_folder("discard");
    let name = s.prj.pages[0].name.clone();
    let txn = rename_page(&s.prj, &name, "From the command line");
    let Answer::Applied { .. } = ask(&mut s, Request::Apply(txn)) else { panic!("applied") };
    s.edit(Origin::Editor, "rename", |p| p.info.name = "Discarded".into());
    s.fold_committed();
    assert!(s.raise.held);
    s.discard_unfolded();
    let Answer::Refused(_) = ask(&mut s, Request::Fold) else { panic!("the files lack the changes") };
    drop(s);
    let s = open_folder(&manifest);
    assert_eq!(s.prj.pages[0].name, "From the command line", "confirmed to the other program");
    assert!(s.prj.pages[0].symbols.is_empty() && s.prj.info.name != "Discarded");
}

#[test]
fn a_request_that_waits_for_the_end_of_an_edit_is_not_done_in_the_project_opened_next() {
    let (_dir, manifest) = project_folder("next");
    let mut s = open_folder(&manifest);
    let name = s.prj.pages[0].name.clone();
    let txn = rename_page(&s.prj, &name, "From the command line");
    let dir = manifest.parent().unwrap().to_path_buf();
    let asking = std::thread::spawn(move || {
        let Ok(Join::Joined(client)) = Client::join(&openecraft_core::fsys::Native, &dir) else { panic!("joins the host") };
        client.apply(&txn)
    });
    let start = std::time::Instant::now();
    while !s.has_requests() && start.elapsed() < std::time::Duration::from_secs(10) {
        s.serve_clients(false);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(s.has_requests(), "kept for the end of the edit");
    // The same pages in a project that is no folder: the transaction would fit.
    s.replace(demo_project(), None, None);
    assert!(!s.has_requests() && !s.serve_clients(true));
    assert_eq!(s.prj.pages[0].name, name);
    assert!(asking.join().unwrap().is_err(), "the other program hears that it is not done");
}
