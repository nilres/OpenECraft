use super::*;
use crate::app::{edit_copy, Replace};
use crate::projects::MAIN;
use crate::session::Session;
use openecraft_core::model::forms::Form;
use openecraft_core::model::symlib::UserSymbol;
use openecraft_core::model::Project;
use openecraft_core::store::{layout, ProjectFolder};
use std::path::Path;
use std::sync::{Arc, Mutex};

const ACME: &str = "acme";

/// The jobs started: none is over, as with a share that does not answer, before the test runs it.
type Held = Arc<Mutex<Vec<openecraft_jobs::Work>>>;

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

fn manifest(dir: &Path) -> PathBuf {
    std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap()
}

fn read(dir: &Path) -> Project {
    ProjectFolder::open(&manifest(dir)).unwrap().load().unwrap().project
}

fn block(text: &str) -> Form {
    Form { name: "Client".into(), ..serde_json::from_value(serde_json::json!({ "items": [{ "type": "Text", "pos": { "x": 1, "y": 2 }, "text": text, "size": 2, "anchor": "Left" }] })).unwrap() }
}

fn symbol(prj: &Project) -> &str {
    &prj.symbols.iter().find(|s| s.key == "user:x").unwrap().name
}

fn has_block(prj: &Project, text: &str) -> bool {
    prj.standards.libraries[ACME].title_block == [block(text)]
}

/// The project folder `plant` with a master for the standard acme, which it follows, and one for General, which it does
/// not. Each has a newer state of one item.
fn folders(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("openecraft-library-reads-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut prj = openecraft_core::sample::demo_project();
    prj.symbols.push(UserSymbol { key: "user:x".into(), name: "X".into(), ..Default::default() });
    prj.standards.order = vec![ACME.into()];
    prj.standards.libraries.entry(ACME.into()).or_default().title_block.push(block("old"));
    for standard in [ACME, GENERAL] {
        prj.standards.masters.insert(standard.into(), dir.join(standard).display().to_string());
    }
    prj.standards.followed.insert(ACME.into());
    ProjectFolder::create(&dir.join("plant"), &prj).unwrap();
    for standard in [ACME, GENERAL] {
        copy_tree(&dir.join("plant"), &dir.join(standard));
        let mut master = Session::new(Project::default(), None);
        master.replace(read(&dir.join(standard)), Some(manifest(&dir.join(standard)).display().to_string()), None);
        edit_copy(&mut master, "edit_library", |p| {
            match standard {
                ACME => p.standards.libraries.get_mut(ACME).unwrap().title_block = vec![block("new")],
                _ => p.symbols.iter_mut().find(|s| s.key == "user:x").unwrap().name = "X 2".into(),
            }
            Ok(())
        })
        .unwrap();
        master.fold_now();
    }
    dir
}

/// The app with the project of [`folders`] just opened, its masters trusted.
fn app(tag: &str) -> (App, egui::Context, PathBuf, Held) {
    let dir = folders(tag);
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.autosave.use_store_for_test(openecraft_ui::io::Store::at(dir.join("store").display().to_string()));
    let held = Held::default();
    let jobs = held.clone();
    app.library_reads.runner = Some(Runner::new(move |work| jobs.lock().unwrap().push(work), || {}));
    for standard in [ACME, GENERAL] {
        app.library_masters.trust(&dir.join(standard).display().to_string());
    }
    app.replace_project(read(&dir.join("plant")), Some(manifest(&dir.join("plant")).display().to_string()));
    app.closed = false;
    app.messages.clear();
    (app, ctx, dir, held)
}

/// Some frames, until nothing waits for the files of the project.
fn frames(app: &mut App, ctx: &egui::Context) {
    let start = std::time::Instant::now();
    let mut quiet = 0;
    while quiet < 4 {
        assert!(start.elapsed() < std::time::Duration::from_secs(30), "waited in vain");
        app.go_on_leaving(ctx);
        app.watch_library(ctx);
        ctx.run_ui(egui::RawInput::default(), |ui| {
            app.dialogs.begin(false, &[]);
            app.library_sync_window(ui.ctx());
        })
        .drop_without_applying_deltas();
        quiet = if app.is_leaving() { 0 } else { quiet + 1 };
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

/// The share answers the read started last.
fn answer(held: &Held) {
    let work = held.lock().unwrap().pop().expect("a read was started");
    work();
}

fn started(held: &Held) -> usize {
    held.lock().unwrap().len()
}

fn told(app: &App, text: &str) -> usize {
    app.messages.iter().filter(|m| m.text == text).count()
}

fn end(app: App, dir: &Path) {
    drop(app);
    let _ = std::fs::remove_dir_all(dir);
}

/// The frames go on while a master is read; the next is read once the files have what was taken from the one before, and
/// the dialog comes once.
#[test]
fn masters_are_read_beside_the_window_one_after_the_other() {
    let (mut app, ctx, dir, held) = app("order");
    frames(&mut app, &ctx);
    assert_eq!((started(&held), app.library_reads.list.len()), (1, 2), "the first only");
    assert!(app.messages.is_empty() && app.library_sync.dialog.is_none() && !app.is_waiting());
    assert!(has_block(&app.session.prj, "old"));
    answer(&held);
    frames(&mut app, &ctx);
    assert!(has_block(&app.session.prj, "new") && has_block(&read(&dir.join("plant")), "new"), "followed, and in the files");
    assert_eq!(told(&app, &tr_fmt!("{} library items taken from the master library the project follows", 1)), 1);
    assert_eq!(started(&held), 1, "the second");
    assert!(app.library_sync.dialog.is_none());
    answer(&held);
    frames(&mut app, &ctx);
    let newer = tr("The master library has newer library items: check them before you synchronize");
    assert_eq!((app.library_sync.dialog.as_ref().map(SyncDialog::standard), app.library_sync.waiting.len(), told(&app, newer)), (Some(GENERAL), 0, 1));
    assert_eq!(symbol(&app.session.prj), "X", "nothing is taken without the dialog");
    app.close_library_sync(&ctx);
    frames(&mut app, &ctx);
    assert!(app.library_sync.dialog.is_none() && app.library_reads.list.is_empty());
    assert_eq!((started(&held), told(&app, newer)), (0, 1), "asked once");
    end(app, &dir);
}

#[test]
fn a_master_that_cannot_be_read_is_told_once_and_the_next_one_is_read() {
    let (mut app, ctx, dir, held) = app("unreadable");
    frames(&mut app, &ctx);
    std::fs::remove_dir_all(dir.join(ACME)).unwrap();
    answer(&held);
    frames(&mut app, &ctx);
    let failed = |app: &App| app.messages.iter().filter(|m| m.level == crate::style::Level::Warning && m.text.contains(ACME)).count();
    assert_eq!((failed(&app), started(&held)), (1, 1));
    answer(&held);
    frames(&mut app, &ctx);
    assert!(app.library_sync.dialog.is_some());
    assert_eq!((failed(&app), started(&held)), (1, 0));
    end(app, &dir);
}

/// What was read for a project is of no other one, whichever took its place or is in front.
#[test]
fn what_was_read_belongs_to_its_project() {
    let (mut app, ctx, dir, held) = app("belongs");
    frames(&mut app, &ctx);
    app.open_project_window(Project::new_with_id(), None);
    let window = *app.projects.ids().last().unwrap();
    app.bring_to_front(window);
    answer(&held);
    frames(&mut app, &ctx);
    assert_eq!(app.current, window, "the project in front stays there");
    assert!(has_block(&app.session_of(MAIN).unwrap().prj, "new") && app.session.prj.standards.libraries.is_empty());
    answer(&held);
    frames(&mut app, &ctx);
    assert_eq!((app.current, app.library_sync.project, app.library_sync.dialog.is_some()), (window, MAIN, true));
    app.bring_to_front(MAIN);
    app.close_library_sync(&ctx);
    frames(&mut app, &ctx);

    // Another project takes the place of the one it is read for, or its window is closed.
    let plant = (read(&dir.join("plant")), manifest(&dir.join("plant")).display().to_string());
    for in_window in [false, true] {
        let project = if in_window { window } else { MAIN };
        app.bring_to_front(project);
        app.replace_project(plant.0.clone(), Some(plant.1.clone()));
        app.start_library_sync(&ctx, GENERAL, false);
        frames(&mut app, &ctx);
        assert!(started(&held) > 0, "{in_window}");
        if in_window {
            app.shell.windows.remove(crate::dock::Pane::Project(window));
            app.bring_to_front(MAIN);
            let start = std::time::Instant::now();
            while app.projects.ids().contains(&window) {
                assert!(start.elapsed() < std::time::Duration::from_secs(30), "waited in vain");
                app.close_orphans(&ctx);
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        } else {
            app.replace_project(Project::new_with_id(), None);
        }
        app.messages.clear();
        while started(&held) > 0 {
            answer(&held);
        }
        frames(&mut app, &ctx);
        assert!(app.library_reads.list.is_empty() && app.library_sync.dialog.is_none() && app.library_syncs.is_empty(), "{in_window}");
        assert!(app.messages.is_empty(), "{in_window}: {:?}", app.messages.iter().map(|m| &m.text).collect::<Vec<_>>());
    }
    end(app, &dir);
}

/// The project names another master by the time the one before is read: nothing is taken from that one.
#[test]
fn nothing_comes_from_a_master_the_project_names_no_more() {
    let (mut app, ctx, dir, held) = app("renamed");
    frames(&mut app, &ctx);
    edit_copy(&mut app.session, "set_library_master", |p| {
        p.standards.masters.clear();
        Ok(())
    })
    .unwrap();
    while started(&held) > 0 {
        answer(&held);
        frames(&mut app, &ctx);
    }
    assert!(has_block(&app.session.prj, "old") && app.library_sync.dialog.is_none() && app.library_reads.list.is_empty());
    end(app, &dir);
}

#[test]
fn closing_waits_for_no_share() {
    let (mut app, ctx, dir, held) = app("closing");
    frames(&mut app, &ctx);
    assert_eq!(started(&held), 1);
    app.request_replace(&ctx, Replace::Close { restart: false });
    let start = std::time::Instant::now();
    while app.is_leaving() {
        assert!(start.elapsed() < std::time::Duration::from_secs(30), "waited in vain");
        app.go_on_leaving(&ctx);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(app.shutdown.is_some());
    assert_eq!(started(&held), 1, "still not read");
    end(app, &dir);
}

/// The user asks while a master of the project just opened does not answer; the folder of the dialog is read again for what
/// can be sent back.
#[test]
fn a_sync_asked_for_waits_for_no_other_read() {
    let (mut app, ctx, dir, held) = app("asked");
    frames(&mut app, &ctx);
    let hangs = held.lock().unwrap().pop().unwrap();
    app.start_library_sync(&ctx, GENERAL, false);
    frames(&mut app, &ctx);
    assert_eq!((started(&held), app.library_reads.list.len()), (1, 2), "in the place of the read that was to come");
    answer(&held);
    frames(&mut app, &ctx);
    assert_eq!(app.library_sync.dialog.as_ref().map(SyncDialog::standard), Some(GENERAL));

    let source = app.library_sync.dialog.as_ref().unwrap().source.display().to_string();
    app.read_library_folder(GENERAL, source.clone(), What::Send);
    frames(&mut app, &ctx);
    assert!(app.library_sync.send.is_none());
    answer(&held);
    frames(&mut app, &ctx);
    assert!(app.library_sync.send.is_some() && app.library_sync.error.is_none(), "{:?}", app.library_sync.error);
    // Asked in a dialog that is closed by then: nothing is shown.
    app.read_library_folder(GENERAL, source, What::Send);
    frames(&mut app, &ctx);
    (app.library_sync.dialog, app.library_sync.send) = (None, None);
    answer(&held);
    frames(&mut app, &ctx);
    assert!(app.library_sync.dialog.is_none() && app.library_sync.send.is_none());
    hangs();
    frames(&mut app, &ctx);
    assert!(has_block(&app.session.prj, "new"), "the share answered after all");
    end(app, &dir);
}
