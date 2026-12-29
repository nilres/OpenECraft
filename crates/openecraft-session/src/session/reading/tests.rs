use super::*;
use crate::session::folding::{gated, manifest, names, rarely, rename_page, taken_in, threads, Gated};
use openecraft_core::engine::{Origin, PropRef, Value};
use openecraft_core::store::FolderStore;
use std::time::{Duration, Instant};

const PATIENCE: Duration = Duration::from_secs(30);

fn page_file(s: &Session, page: usize) -> PathBuf {
    manifest().parent().unwrap().join(format!("pages/{}.json", s.prj.pages[page].id))
}

/// Another program renames the page `page` in the files.
fn rename_theirs(gated: &Gated, s: &Session, page: usize) {
    let path = page_file(s, page);
    let old = String::from_utf8(gated.fs.read(&path).unwrap()).unwrap();
    let new = old.replace(&format!("\"{}\"", s.prj.pages[page].name), "\"Theirs\"");
    assert_ne!(old, new);
    gated.fs.write(&path, new.as_bytes()).unwrap();
}

fn on_disk(gated: &Gated) -> Project {
    let fs: Fs = gated.fs.clone();
    ProjectFolderStore::open_in(&fs, &manifest()).unwrap().load().unwrap().project
}

/// A Save that found the first page changed by another program, which was edited here too: its read has yet to start.
fn found() -> (Arc<Gated>, Session) {
    let (gated, mut s) = gated();
    rarely(&mut s);
    rename_theirs(&gated, &s, 0);
    s.edit(Origin::Editor, "describe_page", |p| p.pages[0].description = "Ours".into());
    assert!(s.save_beside());
    s.wait_folded();
    s.commit(true);
    assert!(s.foreign.is_some() && s.is_saving() && !s.save_unmade(), "the Save waits for the files");
    (gated, s)
}

/// Frames of the editor until the Save is over.
fn until_saved(s: &mut Session) {
    let start = Instant::now();
    while s.is_saving() && !s.save_unmade() {
        assert!(start.elapsed() < PATIENCE, "waited in vain");
        s.commit(true);
        s.serve_clients(true);
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn an_edit_made_while_the_files_of_others_are_read_is_not_lost_and_writes_over_none() {
    let (gated, mut s) = found();
    gated.set(|g| g.stuck = true);
    s.serve_clients(true);
    assert!(s.reading.is_some() && s.prj.pages[0].name != "Theirs", "the window goes on");
    rename_page(&mut s, 1, "Meanwhile");
    s.edit(Origin::Editor, "describe_page", |p| p.pages[0].description = "Ours since".into());
    s.commit(true);
    s.fold_beside();
    assert!(s.folding.is_none(), "nothing is written while they are read");
    assert_eq!(on_disk(&gated).pages[0].name, "Theirs");
    gated.set(|g| g.stuck = false);
    until_saved(&mut s);
    assert_eq!((s.take_saved(), s.dirty(), s.replay_conflicts().len()), (Some(true), false, 0));
    for prj in [&on_disk(&gated), &s.prj.project] {
        assert_eq!((names(prj), prj.pages[0].description.as_str()), (["Theirs", "Meanwhile"], "Ours since"));
    }
    // The steps made here can be undone, theirs is none.
    for _ in 0..3 {
        s.undo();
    }
    assert_eq!((s.prj.pages[0].name.as_str(), s.prj.pages[0].description.as_str()), ("Theirs", openecraft_core::sample::demo_project().pages[0].description.as_str()));
}

/// Where both changed one value the files keep theirs, and the user decides.
#[test]
fn a_value_changed_here_while_the_files_are_read_is_a_conflict() {
    let (gated, mut s) = found();
    gated.set(|g| g.stuck = true);
    s.serve_clients(true);
    rename_page(&mut s, 0, "Ours");
    s.commit(true);
    gated.set(|g| g.stuck = false);
    until_saved(&mut s);
    assert_eq!((on_disk(&gated).pages[0].name.as_str(), s.prj.pages[0].name.as_str(), s.replay_conflicts().len()), ("Theirs", "Theirs", 1));
}

#[test]
fn the_files_read_wait_for_the_end_of_an_edit() {
    let (gated, mut s) = found();
    s.serve_clients(true);
    let op = TypedOp::set(&s.prj, s.prj.pages[1].id, PropRef::PageName, Value::Text("Typed".into())).unwrap();
    s.apply_typed(vec![op]).unwrap();
    if let Some(reading) = &s.reading {
        reading.job.wait();
    }
    s.serve_clients(true);
    assert!(s.has_open_ops() && s.foreign.is_some() && s.prj.pages[0].name != "Theirs");
    until_saved(&mut s);
    assert_eq!((s.take_saved(), names(&on_disk(&gated)), names(&s.prj)), (Some(true), ["Theirs", "Typed"], ["Theirs", "Typed"]));
}

/// A step in every frame: the files are read once, and in place after a few rounds.
#[test]
fn a_user_who_does_not_pause_gets_the_files_of_others() {
    let (gated, mut s) = found();
    let mut frames = 0;
    while s.foreign.is_some() {
        s.serve_clients(true);
        if let Some(reading) = &s.reading {
            reading.job.wait();
        }
        rename_page(&mut s, 1, &format!("Name {frames}"));
        s.commit(true);
        frames += 1;
        assert!(frames < REDONE + 4, "never in place");
    }
    until_saved(&mut s);
    s.fold_now();
    assert_eq!(names(&on_disk(&gated)), ["Theirs", format!("Name {}", frames - 1).as_str()]);
}

/// How the files read come in place.
#[derive(Debug, PartialEq)]
enum Way {
    Job,
    /// After the last repeat, on the window's thread.
    Window,
    /// What waits takes the read under way.
    Now,
}

/// The fold wrote nothing: steps since, on what it would have written, are no change of others.
#[test]
fn steps_since_the_fold_on_what_it_wrote_are_kept_without_a_conflict() {
    for way in [Way::Job, Way::Window, Way::Now] {
        let (gated, mut s) = gated();
        rarely(&mut s);
        rename_theirs(&gated, &s, 0);
        let was = s.prj.pages[1].name.clone();
        let id = s.prj.project.clone().new_id();
        s.edit(Origin::Editor, "describe_page", |p| p.pages[0].description = "Ours".into());
        s.edit(Origin::Editor, "add_text", |p| {
            let id = p.new_id();
            p.pages[1].texts.push(openecraft_core::model::TextItem { id, text: "Made".into(), ..Default::default() });
        });
        s.edit(Origin::Editor, "describe_page", |p| p.pages[1].description = "A".into());
        rename_page(&mut s, 1, "Taken back");
        assert!(s.save_beside());
        s.wait_folded();
        s.commit(true);
        assert!(s.foreign.is_some());
        let files = on_disk(&gated);
        assert_eq!((names(&files), files.pages[1].texts.iter().any(|t| t.id == id)), (["Theirs", was.as_str()], false), "the fold wrote nothing");
        gated.set(|g| g.stuck = true);
        s.serve_clients(true);
        assert!(s.reading.is_some());
        s.undo();
        s.edit(Origin::Editor, "change_text", |p| p.pages[1].texts.iter_mut().filter(|t| t.id == id).for_each(|t| t.text = "Changed".into()));
        s.edit(Origin::Editor, "describe_page", |p| p.pages[1].description = "B".into());
        s.commit(true);
        if way == Way::Window {
            s.reading.as_mut().unwrap().redone = REDONE;
        }
        gated.set(|g| g.stuck = false);
        match way {
            Way::Job => {}
            Way::Window => {
                s.reading.as_ref().unwrap().job.wait();
                s.serve_clients(true);
                assert!(s.foreign.is_none(), "the window did it");
            }
            Way::Now => s.fold_now(),
        }
        until_saved(&mut s);
        s.finish_fold();
        for prj in [&on_disk(&gated), &s.prj.project] {
            let text = prj.pages[1].texts.iter().find(|t| t.id == id).map(|t| t.text.as_str());
            assert_eq!((names(prj), prj.pages[0].description.as_str()), (["Theirs", was.as_str()], "Ours"), "{way:?}");
            assert_eq!((prj.pages[1].description.as_str(), text), ("B", Some("Changed")), "{way:?}");
        }
        assert_eq!(s.replay_conflicts().len(), 0, "{way:?}");
    }
}

/// The state of the app is stored without waiting for the read: the journal has what the files lack.
#[test]
fn keeping_the_edits_for_the_next_start_does_not_wait_for_the_files_of_others() {
    let (gated, mut s) = found();
    gated.set(|g| g.stuck = true);
    s.serve_clients(true);
    rename_page(&mut s, 1, "Meanwhile");
    s.keep_committed();
    // A copy would be written over the files of others at the next start.
    assert!(s.reading.is_some() && s.foreign.is_some() && s.dirty() && !s.needs_copy());
    s.journal.as_mut().unwrap().flush().unwrap();
    gated.set(|g| (g.killed, g.stuck) = (true, false));
    s.leave_reading();
    std::mem::forget(s);
    let again = crate::session::folding::open(gated.fs.clone());
    assert_eq!((names(&again.prj), again.prj.pages[0].description.as_str()), (["Theirs", "Meanwhile"], "Ours"));
}

/// Changes without a line are only in the project: the copy stored has to have them.
#[test]
fn a_project_restored_with_unsaved_changes_needs_its_copy_while_the_files_wait() {
    let (gated, mut s) = gated();
    rarely(&mut s);
    rename_theirs(&gated, &s, 0);
    s.edit(Origin::Editor, "describe_page", |p| p.pages[0].description = "Ours".into());
    s.mark_unsaved();
    s.fold_beside();
    s.wait_folded();
    s.commit(true);
    assert!(s.foreign.is_some() && s.needs_copy());
}

/// It is in memory only, also once the files are read, until the next fold is over.
#[test]
fn a_change_without_a_line_needs_the_copy_until_the_fold_after_the_read() {
    for before_the_fold in [true, false] {
        let (gated, mut s) = gated();
        rarely(&mut s);
        rename_theirs(&gated, &s, 0);
        s.edit(Origin::Editor, "describe_page", |p| p.pages[0].description = "Ours".into());
        s.commit(true);
        if before_the_fold {
            s.unfolded_since = Some(0);
        }
        s.fold_beside();
        s.wait_folded();
        s.take_folded();
        assert!(s.foreign.is_some());
        if !before_the_fold {
            s.unfolded_since = Some(0);
        }
        gated.set(|g| g.pass = Some(0));
        taken_in(&mut s);
        assert!(s.folding.is_some() && s.needs_copy(), "{before_the_fold}");
        gated.set(|g| g.pass = None);
        s.wait_folded();
        s.commit(true);
        assert!(!s.needs_copy() && !s.dirty());
    }
}

#[test]
fn before_the_project_is_left_the_files_of_others_are_read_beside_the_window() {
    let (gated, mut s) = found();
    gated.set(|g| g.stuck = true);
    assert!(!s.settle(true, true) && s.reading.is_some());
    rename_page(&mut s, 1, "Meanwhile");
    gated.set(|g| g.stuck = false);
    let start = Instant::now();
    while !s.settle(true, true) {
        assert!(start.elapsed() < PATIENCE, "waited in vain");
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!((s.dirty(), names(&on_disk(&gated)), names(&s.prj)), (false, ["Theirs", "Meanwhile"], ["Theirs", "Meanwhile"]));
}

/// Another program renames the first page, and its file is cut short for now: returns it whole.
fn cut_short(gated: &Gated, s: &Session) -> Vec<u8> {
    rename_theirs(gated, s, 0);
    let path = page_file(s, 0);
    let whole = gated.fs.read(&path).unwrap();
    gated.fs.write(&path, b"{").unwrap();
    whole
}

/// Another program changes a second file after a fold: that file holds the state of this fold, the others that of the next one.
#[test]
fn a_file_changed_by_others_between_two_folds_is_compared_with_the_fold_that_wrote_it() {
    for taken_back in [false, true] {
        let (gated, mut s) = gated();
        rarely(&mut s);
        let theirs = cut_short(&gated, &s);
        let was = s.prj.pages[1].description.clone();
        let describe = |s: &mut Session, page: usize, text: &str| {
            s.edit(Origin::Editor, "describe_page", |p| p.pages[page].description = text.into());
            s.commit(true);
        };
        describe(&mut s, 2, "A");
        describe(&mut s, 1, "A");
        s.fold_now();
        assert!(s.foreign.is_some());
        gated.fs.write(&page_file(&s, 0), &theirs).unwrap();
        assert_eq!(on_disk(&gated).pages[1].description, "A", "written beside the file that could not be read");
        rename_theirs(&gated, &s, 1);
        if taken_back { s.undo() } else { describe(&mut s, 1, "B") }
        describe(&mut s, 2, "B");
        describe(&mut s, 0, "Ours");
        s.fold_now();
        assert!(s.foreign.is_none());
        let last = if taken_back { was.as_str() } else { "B" };
        for prj in [&on_disk(&gated), &s.prj.project] {
            assert_eq!((names(prj), prj.pages[0].description.as_str()), (["Theirs", "Theirs"], "Ours"));
            assert_eq!((prj.pages[1].description.as_str(), prj.pages[2].description.as_str()), (last, "B"));
        }
        assert_eq!(s.replay_conflicts().len(), 0, "{taken_back}");
    }
}

/// What the last fold wrote and another program took back or changed on purpose stays as it is there, without a conflict.
#[test]
fn what_others_made_of_the_last_fold_stays() {
    for put_back in [true, false] {
        let (gated, mut s) = gated();
        rarely(&mut s);
        let theirs = cut_short(&gated, &s);
        let fold = |s: &mut Session, text: &str, id: Option<u64>| {
            s.edit(Origin::Editor, "describe_page", |p| {
                p.pages[1].description = text.into();
                p.pages[1].texts.extend(id.map(|id| openecraft_core::model::TextItem { id, text: "Ours".into(), ..Default::default() }));
            });
            s.commit(true);
            s.fold_now();
            assert!(s.foreign.is_some() && s.folded_rev == Some(s.history.rev), "written beside the file that cannot be read");
        };
        fold(&mut s, "A", None);
        let dir = manifest().parent().unwrap().to_path_buf();
        let paths = openecraft_core::storage::page_files(&format!("pages/{}.json", s.prj.pages[1].id)).into_iter().map(|name| dir.join(name));
        let first: Vec<_> = paths.map(|path| (gated.fs.read(&path).ok(), path)).collect();
        let id = s.prj.project.clone().new_id();
        fold(&mut s, "B", Some(id));
        gated.fs.write(&page_file(&s, 0), &theirs).unwrap();
        assert_eq!(on_disk(&gated).pages[1].description, "B");
        for (old, path) in first {
            match old {
                Some(old) if put_back => gated.fs.write(&path, &old).unwrap(),
                None if put_back => _ = gated.fs.remove_file(&path),
                _ => {
                    let Ok(now) = gated.fs.read(&path) else { continue };
                    gated.fs.write(&path, String::from_utf8(now).unwrap().replace("\"Ours\"", "\"Theirs\"").as_bytes()).unwrap();
                }
            }
        }
        s.fold_now();
        assert!(s.foreign.is_none());
        for prj in [&on_disk(&gated), &s.prj.project] {
            let text = prj.pages[1].texts.iter().find(|t| t.id == id).map(|t| t.text.as_str());
            assert_eq!((prj.pages[1].description.as_str(), text), if put_back { ("A", None) } else { ("B", Some("Theirs")) });
            assert_eq!(prj.pages[0].name, "Theirs");
        }
        assert_eq!(s.replay_conflicts().len(), 0, "{put_back}");
    }
}

/// The fold stops for the file of a device both changed; another one is undone or changed while the files are read.
#[test]
fn a_device_undone_while_the_file_of_another_is_read_stays_undone() {
    use openecraft_core::storage;
    for undone in [true, false] {
        let (gated, mut s) = gated();
        rarely(&mut s);
        let path = |s: &Session, tag: &str| storage::device_path(s.prj.names.get(tag).copied().unwrap());
        let x = s.prj.devices.keys().next().unwrap().clone();
        let y = s.prj.devices.keys().find(|tag| path(&s, tag) != path(&s, &x)).unwrap().clone();
        let was = s.prj.devices[&y].description.clone();
        let mut theirs = s.prj.project.clone();
        theirs.devices.get_mut(&x).unwrap().description = "Theirs".into();
        let (name, dir) = (path(&s, &x), manifest().parent().unwrap().to_path_buf());
        gated.fs.write(&dir.join(&name), &storage::split(&theirs).unwrap()[&name]).unwrap();
        let describe = |s: &mut Session, tag: &str, text: &str, new: bool| {
            s.edit(Origin::Editor, "describe_device", |p| {
                p.devices.get_mut(tag).unwrap().description = text.into();
                if new {
                    p.devices.entry("-NEW901".into()).or_default().description = "New".into();
                }
            });
            s.commit(true);
        };
        describe(&mut s, &x, "Ours", false);
        describe(&mut s, &y, "B", true);
        s.fold_beside();
        s.wait_folded();
        s.take_folded();
        assert!(s.foreign.is_some() && on_disk(&gated).devices[&y].description == was);
        gated.set(|g| g.stuck = true);
        s.serve_clients(true);
        assert!(s.reading.is_some());
        if undone { s.undo() } else { describe(&mut s, &y, "C", false) }
        s.commit(true);
        gated.set(|g| g.stuck = false);
        s.fold_now();
        assert!(s.foreign.is_none());
        for prj in [&on_disk(&gated), &s.prj.project] {
            assert_eq!((prj.devices[&x].description.as_str(), prj.devices[&y].description.as_str()), ("Theirs", if undone { was.as_str() } else { "C" }));
            assert_eq!(prj.devices.contains_key("-NEW901"), !undone);
        }
        assert_eq!(s.replay_conflicts().len(), 1, "{undone}: of the device both changed");
    }
}

/// A read that ended with a panic may have made the files known: a fold would write over them.
#[test]
fn after_a_panic_of_the_read_nothing_is_folded_before_the_files_are_read() {
    let (gated, mut s) = found();
    let job = threads().start::<_, ()>("", |_| -> Result<Read, String> { panic!("of the test") });
    job.wait();
    s.foreign.as_mut().unwrap().unread = true;
    s.reading = Some(Reading { job, place: s.place_of_files().unwrap(), unread: false, redone: 0 });
    s.serve_clients(true);
    assert!(s.reading.is_none() && s.foreign.as_ref().unwrap().unread && s.take_saved() == Some(false));
    rename_page(&mut s, 1, "Since");
    s.commit(true);
    s.fold_beside();
    assert!(s.folding.is_none());
    assert_eq!(on_disk(&gated).pages[0].name, "Theirs");
    assert!(s.save_beside());
    until_saved(&mut s);
    assert_eq!((s.take_saved(), names(&on_disk(&gated))), (Some(true), ["Theirs", "Since"]));
}

/// Only the comparison of the whole project found the file, and nothing was changed since; or the user discards.
#[test]
fn closing_waits_for_the_read_under_way() {
    use std::sync::atomic::{AtomicBool, Ordering};
    for discard in [false, true] {
        let (gated, mut s) = gated();
        rarely(&mut s);
        rename_page(&mut s, 1, "Ours");
        s.fold_now();
        rename_theirs(&gated, &s, 0);
        assert!(s.save_beside());
        s.wait_folded();
        s.commit(true);
        assert!(s.foreign.is_some() && s.unfolded_since.is_none());
        gated.set(|g| g.stuck = true);
        s.serve_clients(true);
        assert!(s.reading.is_some());
        if discard {
            s.discard_unfolded();
        }
        let open = Arc::new(AtomicBool::new(false));
        let opener = std::thread::spawn({
            let (gated, open) = (gated.clone(), open.clone());
            move || {
                std::thread::sleep(Duration::from_millis(50));
                open.store(true, Ordering::SeqCst);
                gated.set(|g| g.stuck = false);
            }
        });
        drop(s);
        assert!(open.load(Ordering::SeqCst), "left while the job read, discard: {discard}");
        opener.join().unwrap();
        assert_eq!(names(&on_disk(&gated)), ["Theirs", "Ours"]);
    }
}

/// The question about unsaved changes comes after it: nothing made here is unsaved.
#[test]
fn before_the_question_of_a_close_the_project_has_the_files_of_others() {
    let (gated, mut s) = gated();
    rarely(&mut s);
    rename_theirs(&gated, &s, 0);
    rename_page(&mut s, 1, "Ours");
    assert!(s.save_beside());
    s.wait_folded();
    s.commit(true);
    assert!(s.foreign.is_some() && s.dirty());
    assert!(s.fold_committed());
    assert_eq!((s.dirty(), names(&s.prj)), (false, ["Theirs", "Ours"]));
}

#[test]
fn a_save_made_again_over_files_that_cannot_be_read_tells_why() {
    let (gated, mut s) = found();
    gated.fs.write(&page_file(&s, 0), b"{").unwrap();
    s.finish_fold();
    assert_eq!((s.take_saved(), s.take_save_refused()), (Some(false), None));
    assert!(s.save_again_beside());
    assert_eq!((s.take_saved(), s.take_save_error()), (Some(false), None), "told once");
    assert!(s.take_save_refused().is_some_and(|why| !why.is_empty()));
}

#[test]
fn closing_while_the_files_are_read_loses_neither_change() {
    let (gated, mut s) = found();
    gated.set(|g| g.stuck = true);
    s.serve_clients(true);
    rename_page(&mut s, 1, "At the end");
    let opener = std::thread::spawn({
        let gated = gated.clone();
        move || {
            std::thread::sleep(Duration::from_millis(50));
            gated.set(|g| g.stuck = false);
        }
    });
    drop(s);
    opener.join().unwrap();
    let files = on_disk(&gated);
    assert_eq!((names(&files), files.pages[0].description.as_str()), (["Theirs", "At the end"], "Ours"));
}

#[test]
fn files_that_cannot_be_read_end_the_save_with_the_reason_and_are_tried_again() {
    let (gated, mut s) = found();
    let path = page_file(&s, 0);
    let whole = gated.fs.read(&path).unwrap();
    gated.fs.write(&path, b"{").unwrap();
    until_saved(&mut s);
    assert_eq!((s.take_saved(), s.take_save_error()), (Some(false), None), "told once");
    assert!(s.take_save_refused().is_some_and(|why| !why.is_empty()) && s.dirty());
    assert_eq!(gated.fs.read(&path).unwrap(), b"{", "not written over");
    gated.fs.write(&path, &whole).unwrap();
    assert!(s.save_beside());
    s.serve_clients(true);
    assert!(s.reading.is_some() || s.foreign.is_none(), "at once, not after the wait");
    until_saved(&mut s);
    assert_eq!((s.take_saved(), on_disk(&gated).pages[0].description.as_str(), s.prj.pages[0].name.as_str()), (Some(true), "Ours", "Theirs"));
}

/// Another program has the turn of the folder: the fold after the read waits for it, the window does not.
#[test]
fn the_window_does_not_wait_for_the_lock_after_the_files_of_others_were_read() {
    let dir = std::env::temp_dir().join(format!("openecraft-session-read-turn-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let manifest = dir.join("plant.oecproj");
    ProjectFolderStore::create(&manifest, &openecraft_core::sample::demo_project()).unwrap();
    let load = || ProjectFolderStore::open(&manifest).unwrap().load().unwrap().project;
    let mut s = Session::new(Project::default(), None);
    s.replace(load(), Some(manifest.display().to_string()), None);
    s.set_runner(Some(threads()));
    rarely(&mut s);
    let page = dir.join(format!("pages/{}.json", s.prj.pages[0].id));
    let old = std::fs::read_to_string(&page).unwrap();
    std::fs::write(&page, old.replace(&format!("\"{}\"", s.prj.pages[0].name), "\"Theirs\"")).unwrap();
    s.edit(Origin::Editor, "describe_page", |p| p.pages[0].description = "Ours".into());
    assert!(s.save_beside());
    s.wait_folded();
    s.commit(true);
    assert!(s.foreign.is_some());
    let held = fold::turn(&openecraft_core::fsys::Native, &dir).unwrap();
    taken_in(&mut s);
    assert!(s.prj.pages[0].name == "Theirs" && s.is_saving() && s.folding.is_some(), "in place, and its fold waits");
    rename_page(&mut s, 1, "Meanwhile");
    s.commit(true);
    assert!(s.is_saving());
    drop(held);
    until_saved(&mut s);
    assert_eq!(s.take_saved(), Some(true));
    drop(s);
    let files = load();
    assert_eq!((names(&files), files.pages[0].description.as_str()), (["Theirs", "Meanwhile"], "Ours"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Another program releases page `page` in the files.
fn release_theirs(gated: &Gated, page: usize) {
    let fs: Fs = gated.fs.clone();
    let mut theirs = ProjectFolderStore::open_in(&fs, &manifest()).unwrap().peek().unwrap().project;
    theirs.pages[page].locked = true;
    let name = format!("pages/{}.json", theirs.pages[page].id);
    fs.write(&manifest().with_file_name(&name), &openecraft_core::storage::split(&theirs).unwrap()[&name]).unwrap();
}

/// A Save beside the window over a page released meanwhile: the job judges the steps, also those made while it reads.
#[test]
fn a_step_on_a_page_released_meanwhile_is_left_out_by_the_job_too() {
    let (gated, mut s) = gated();
    rarely(&mut s);
    let before = s.prj.pages[0].name.clone();
    release_theirs(&gated, 0);
    rename_page(&mut s, 0, "Ours");
    rename_page(&mut s, 1, "Free");
    assert!(s.save_beside());
    s.wait_folded();
    s.commit(true);
    assert_eq!(names(&on_disk(&gated)), [before.as_str(), &openecraft_core::sample::demo_project().pages[1].name], "nothing is written before the steps are judged");
    gated.set(|g| g.stuck = true);
    s.serve_clients(true);
    assert!(s.reading.is_some());
    s.edit(Origin::Editor, "describe_page", |p| p.pages[0].description = "Meanwhile".into());
    s.edit(Origin::Editor, "describe_page", |p| p.pages[1].description = "Free too".into());
    s.commit(true);
    gated.set(|g| g.stuck = false);
    until_saved(&mut s);
    assert_eq!((s.take_saved(), s.replay_conflicts().iter().filter(|c| c.step.is_some()).count()), (Some(true), 2));
    for prj in [&on_disk(&gated), &s.prj.project] {
        assert_eq!((names(prj), prj.pages[0].locked, prj.pages[1].description.as_str()), ([before.as_str(), "Free"], true, "Free too"));
        assert_ne!(prj.pages[0].description, "Meanwhile");
    }
}

/// A user who does not pause: the window makes the last changes again itself, and judges them.
#[test]
fn the_steps_of_a_user_who_does_not_pause_are_judged_by_the_window() {
    let (gated, mut s) = gated();
    rarely(&mut s);
    let before = s.prj.pages[0].name.clone();
    release_theirs(&gated, 0);
    rename_page(&mut s, 1, "Free");
    assert!(s.save_beside());
    let start = Instant::now();
    let mut n = 0;
    while s.foreign.is_some() || !s.prj.pages[0].locked {
        assert!(start.elapsed() < PATIENCE, "waited in vain");
        if !s.prj.pages[0].locked {
            rename_page(&mut s, 0, &format!("Ours {n}"));
            n += 1;
        }
        s.wait_folded();
        s.commit(true);
        s.serve_clients(true);
        if let Some(reading) = &s.reading {
            reading.job.wait();
        }
    }
    s.fold_now();
    assert!(n > 0 && !s.replay_conflicts().is_empty());
    assert_eq!((names(&s.prj), names(&on_disk(&gated))), ([before.as_str(), "Free"], [before.as_str(), "Free"]));
}

/// A split project read again after a save that kept files of others.
#[test]
fn a_split_project_read_after_its_save_leaves_a_released_page_as_it_is() {
    let dir = std::env::temp_dir().join(format!("openecraft-session-kept-released-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let index = dir.join("p.oecp");
    FolderStore::create(&index, &openecraft_core::sample::demo_project()).unwrap();
    let (loaded, read) = FolderStore::read(&index).unwrap();
    let mut s = Session::new(Project::default(), None);
    s.replace(loaded.project, Some(index.display().to_string()), Some(read));
    let before = s.prj.pages[0].name.clone();
    let mut theirs = s.prj.project.clone();
    theirs.pages[0].locked = true;
    let name = format!("pages/{}.json", theirs.pages[0].id);
    std::fs::write(dir.join(&name), &openecraft_core::storage::split(&theirs).unwrap()[&name]).unwrap();
    // A step over the released page and another: the save writes neither.
    let ops = [0, 1].map(|page| Op::Typed(openecraft_core::engine::TypedOp::set(&s.prj, s.prj.pages[page].id, PropRef::PageName, Value::Text("Both".into())).unwrap()));
    s.edit_ops(Origin::Editor, "rename_pages", ops.to_vec()).unwrap();
    assert!(FolderStore::save_to(&index, &s.prj, &mut s.tracked).is_err());
    let now = FolderStore::read(&index).unwrap().0.project;
    assert!(now.pages[0].name == before && now.pages[1].name != "Both", "no half of it");
    // One beside it is saved, then the released page is read, and an edit of it made since waits.
    s.undo();
    rename_page(&mut s, 1, "Free");
    let saved = FolderStore::save_to(&index, &s.prj, &mut s.tracked).unwrap();
    s.saved_with_kept(saved.foreign);
    rename_page(&mut s, 0, "Late");
    s.take_in_kept().unwrap();
    assert_eq!((names(&s.prj), s.prj.pages[0].locked, s.replay_conflicts().len()), ([before.as_str(), "Free"], true, 1));
    let _ = std::fs::remove_dir_all(&dir);
}
