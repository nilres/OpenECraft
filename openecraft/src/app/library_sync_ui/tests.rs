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
/// A standard without a master.
const OTHER: &str = "other";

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
    prj.standards.order = vec![ACME.into(), OTHER.into()];
    for standard in [ACME, OTHER] {
        prj.standards.libraries.entry(standard.into()).or_default().title_block.push(block("old"));
    }
    for standard in [ACME, GENERAL] {
        prj.standards.masters.insert(standard.into(), dir.join(standard).display().to_string());
    }
    prj.standards.followed.insert(ACME.into());
    ProjectFolder::create(&dir.join("plant"), &prj).unwrap();
    for (standard, text) in [(ACME, "new"), (GENERAL, "X 2")] {
        copy_tree(&dir.join("plant"), &dir.join(standard));
        change_master(&dir, standard, text);
    }
    dir
}

/// Somebody gives the item of the master of `standard` that [`folders`] changed the state `text`.
fn change_master(dir: &Path, standard: &str, text: &str) {
    let mut master = Session::new(Project::default(), None);
    master.replace(read(&dir.join(standard)), Some(manifest(&dir.join(standard)).display().to_string()), None);
    edit_copy(&mut master, "edit_library", |p| {
        match standard {
            ACME => p.standards.libraries.get_mut(ACME).unwrap().title_block = vec![block(text)],
            _ => p.symbols.iter_mut().find(|s| s.key == "user:x").unwrap().name = text.into(),
        }
        Ok(())
    })
    .unwrap();
    master.fold_now();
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

fn shown(app: &App) -> Option<&str> {
    app.library_sync.dialog.as_ref().map(SyncDialog::standard)
}

/// Both masters of the project just opened are read, and the dialog that brought is closed.
fn opened(app: &mut App, ctx: &egui::Context, held: &Held) {
    frames(app, ctx);
    for _ in 0..2 {
        answer(held);
        frames(app, ctx);
    }
    app.close_library_sync(ctx);
    frames(app, ctx);
    assert!(shown(app).is_none() && app.library_reads.list.is_empty() && started(held) == 0);
}

/// The user clicks the cross of the dialog: the only thing in it that can be clicked while its folder is read.
fn click_cross(app: &mut App, ctx: &egui::Context) {
    let id = crate::app::dialog::dialog_id("library_sync");
    let layer = egui::LayerId::new(egui::Order::Middle, id);
    let clicked: Vec<egui::Rect> = ctx.viewport(|v| v.prev_pass.widgets.get_layer(layer).filter(|w| w.enabled && w.sense.senses_click() && w.id != id.with("__title_click")).map(|w| w.rect).collect());
    let pos = clicked.iter().min_by(|a, b| a.area().total_cmp(&b.area())).expect("the cross").center();
    let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    for events in [vec![egui::Event::PointerMoved(pos)], vec![button(true)], vec![button(false)]] {
        ctx.run_ui(egui::RawInput { events, ..Default::default() }, |ui| {
            app.dialogs.begin(false, &[]);
            app.library_sync_window(ui.ctx());
        })
        .drop_without_applying_deltas();
    }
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

    app.read_dialog_folder(&ctx, What::Send);
    frames(&mut app, &ctx);
    assert!(app.library_sync.send.is_none());
    answer(&held);
    frames(&mut app, &ctx);
    assert!(app.library_sync.send.is_some() && app.library_sync.error.is_none(), "{:?}", app.library_sync.error);
    // Asked in a dialog that is closed by then: nothing is shown.
    app.read_dialog_folder(&ctx, What::Send);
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

/// The project changed since the plan was made: the folder is read again before anything is taken, so that what was withdrawn
/// there meanwhile does not come.
#[test]
fn a_stale_plan_is_made_again_from_the_folder_as_it_is_now() {
    let (mut app, ctx, dir, held) = app("stale");
    opened(&mut app, &ctx, &held);
    app.start_library_sync(&ctx, GENERAL, false);
    frames(&mut app, &ctx);
    answer(&held);
    frames(&mut app, &ctx);
    let edit = |app: &mut App, n: u32| {
        edit_copy(&mut app.session, "edit_library", |p| {
            p.symbols.push(UserSymbol { key: format!("user:own{n}"), name: "Own".into(), ..Default::default() });
            Ok(())
        })
        .unwrap();
    };
    let row = |app: &App| app.library_sync.dialog.as_ref().unwrap().rows().find(|r| r.name() == "symbol:user:x").map(|r| app.library_sync.dialog.as_ref().unwrap().is_chosen(r));
    assert_eq!(row(&app), Some(true));
    app.library_sync.dialog.as_mut().unwrap().choose("symbol:user:x", false);

    // The master is as it was: the choice is kept.
    edit(&mut app, 1);
    app.take_library_sync(&ctx);
    assert!(app.library_reads.list.iter().any(|r| r.what == What::Again) && app.library_sync.error.is_none());
    frames(&mut app, &ctx);
    answer(&held);
    frames(&mut app, &ctx);
    assert_eq!((row(&app), app.library_sync.error.as_deref()), (Some(false), Some(openecraft_panes::app::stale_list())));

    // The master withdraws the item while the dialog is open.
    app.library_sync.dialog.as_mut().unwrap().choose("symbol:user:x", true);
    change_master(&dir, GENERAL, "X");
    edit(&mut app, 2);
    app.take_library_sync(&ctx);
    frames(&mut app, &ctx);
    answer(&held);
    frames(&mut app, &ctx);
    assert_eq!(app.library_sync.error.as_deref(), Some(openecraft_panes::app::stale_list()));
    app.take_library_sync(&ctx);
    frames(&mut app, &ctx);
    assert_eq!((symbol(&app.session.prj), started(&held)), ("X", 0), "the item withdrawn is not taken");
    end(app, &dir);
}

/// Of two syncs asked for one after the other each comes once its folder is read; those of one click come together.
#[test]
fn a_folder_that_hangs_keeps_no_other_dialog_back() {
    let (mut app, ctx, dir, held) = app("hangs");
    opened(&mut app, &ctx, &held);
    app.start_library_sync(&ctx, ACME, false);
    app.start_library_sync(&ctx, GENERAL, false);
    frames(&mut app, &ctx);
    assert_eq!(started(&held), 2);
    answer(&held);
    frames(&mut app, &ctx);
    assert_eq!((shown(&app), app.library_reads.list.len()), (Some(GENERAL), 1));
    app.read_dialog_folder(&ctx, What::Send);
    frames(&mut app, &ctx);
    answer(&held);
    frames(&mut app, &ctx);
    assert!(app.library_sync.send.is_some());
    answer(&held);
    app.close_library_sync(&ctx);
    frames(&mut app, &ctx);
    assert_eq!((shown(&app), started(&held)), (Some(ACME), 0));
    app.close_library_sync(&ctx);
    frames(&mut app, &ctx);

    for standard in [ACME, GENERAL] {
        app.ask_library_sync(&ctx, standard, false, Some(u64::MAX));
    }
    frames(&mut app, &ctx);
    answer(&held);
    frames(&mut app, &ctx);
    assert_eq!((shown(&app), app.library_reads.list.len()), (None, 2));
    answer(&held);
    frames(&mut app, &ctx);
    assert_eq!((shown(&app), app.library_sync.waiting.len(), app.library_reads.list.len()), (Some(ACME), 1, 0));
    end(app, &dir);
}

fn takes_x(app: &App) -> Option<bool> {
    let dialog = app.library_sync.dialog.as_ref()?;
    dialog.rows().find(|r| r.name() == "symbol:user:x").map(|r| dialog.is_chosen(r))
}

/// What is read while the user works in the dialog of another standard or project waits until that one is closed.
#[test]
fn a_dialog_the_user_works_in_stays() {
    let (mut app, ctx, dir, held) = app("stays");
    opened(&mut app, &ctx, &held);
    app.start_library_sync(&ctx, GENERAL, false);
    frames(&mut app, &ctx);
    answer(&held);
    frames(&mut app, &ctx);
    app.library_sync.dialog.as_mut().unwrap().choose("symbol:user:x", false);
    // Another standard, asked for in the pane while this one is open, and what can be sent back.
    app.start_library_sync(&ctx, ACME, false);
    frames(&mut app, &ctx);
    app.read_dialog_folder(&ctx, What::Send);
    frames(&mut app, &ctx);
    answer(&held);
    frames(&mut app, &ctx);
    app.messages.clear();
    answer(&held);
    frames(&mut app, &ctx);
    let waits = |folder: &str| tr_fmt!("The library in {} was read. It is shown once the open dialog is closed", dir.join(folder).display());
    assert_eq!((shown(&app), takes_x(&app), app.library_sync.send.is_some()), (Some(GENERAL), Some(false), true));
    assert_eq!((app.library_sync.waiting.len(), told(&app, &waits(ACME))), (1, 1));
    app.close_library_sync(&ctx);
    frames(&mut app, &ctx);
    assert_eq!((shown(&app), app.library_sync.send.is_some()), (Some(ACME), false), "told that it comes, so also with nothing to take");
    app.close_library_sync(&ctx);
    frames(&mut app, &ctx);
    assert!(shown(&app).is_none());

    // The same with a dialog of another project.
    app.start_library_sync(&ctx, GENERAL, false);
    frames(&mut app, &ctx);
    answer(&held);
    frames(&mut app, &ctx);
    app.library_sync.dialog.as_mut().unwrap().choose("symbol:user:x", false);
    let mut second = Project::new_with_id();
    second.standards.masters.insert(GENERAL.into(), dir.join(GENERAL).display().to_string());
    app.open_project_window(second, None);
    let window = *app.projects.ids().last().unwrap();
    app.bring_to_front(window);
    frames(&mut app, &ctx);
    app.start_library_sync(&ctx, GENERAL, false);
    app.messages.clear();
    while started(&held) > 0 {
        answer(&held);
        frames(&mut app, &ctx);
    }
    assert_eq!((app.current, app.library_sync.project, takes_x(&app)), (window, MAIN, Some(false)));
    assert_eq!(told(&app, &waits(GENERAL)), 1);
    app.bring_to_front(MAIN);
    app.close_library_sync(&ctx);
    frames(&mut app, &ctx);
    assert_eq!((app.current, app.library_sync.project, shown(&app)), (MAIN, window, Some(GENERAL)));
    end(app, &dir);
}

/// One click on Check reads the folder for all standards that name it: their dialogs come in the order of the standards.
#[test]
fn the_dialogs_of_one_check_come_in_the_order_of_the_standards() {
    let (mut app, ctx, dir, held) = app("check");
    app.library_masters = MasterTrust::default();
    let master = dir.join(ACME).display().to_string();
    edit_copy(&mut app.session, "set_library_master", |p| {
        for standard in [ACME, OTHER, GENERAL] {
            p.standards.masters.insert(standard.into(), master.clone());
        }
        Ok(())
    })
    .unwrap();
    frames(&mut app, &ctx);
    assert_eq!(app.library_masters.asking.iter().map(|(s, _)| s.as_str()).collect::<Vec<_>>(), [ACME, OTHER, GENERAL]);
    openecraft_panes::test_steps::click(&egui::Context::default(), tr("Check master library"), |ui| {
        app.dialogs.begin(false, &[]);
        app.library_sync_window(ui.ctx());
    });
    frames(&mut app, &ctx);
    for _ in 0..3 {
        assert!(shown(&app).is_none() && started(&held) == 1, "one folder, one thread");
        answer(&held);
        frames(&mut app, &ctx);
    }
    for standard in [ACME, OTHER, GENERAL] {
        assert_eq!(shown(&app), Some(standard));
        app.close_library_sync(&ctx);
        frames(&mut app, &ctx);
    }
    assert!(shown(&app).is_none() && app.library_reads.list.is_empty());
    end(app, &dir);
}

/// A share that does not answer holds one thread, however often its folder is asked for, and what is shown in the end was read
/// after the last time.
#[test]
fn one_thread_at_most_reads_a_folder() {
    let (mut app, ctx, dir, held) = app("threads");
    frames(&mut app, &ctx);
    let plant = (read(&dir.join("plant")), manifest(&dir.join("plant")).display().to_string());
    for _ in 0..3 {
        app.replace_project(plant.0.clone(), Some(plant.1.clone()));
        frames(&mut app, &ctx);
        assert_eq!((started(&held), app.library_reads.left.len(), app.library_reads.list.len()), (1, 1, 2));
    }
    app.start_library_sync(&ctx, ACME, false);
    app.start_library_sync(&ctx, ACME, false);
    frames(&mut app, &ctx);
    assert_eq!(started(&held), 2, "the other master, and still one for this folder");
    answer(&held);
    frames(&mut app, &ctx);
    assert_eq!((shown(&app), started(&held)), (Some(GENERAL), 1));

    change_master(&dir, ACME, "newest");
    answer(&held);
    frames(&mut app, &ctx);
    assert!(has_block(&app.session.prj, "old"), "nothing comes from the read nobody wants any more");
    assert_eq!((started(&held), app.library_reads.left.len()), (1, 0), "read now");
    answer(&held);
    frames(&mut app, &ctx);
    assert!(has_block(&app.session.prj, "newest"));
    end(app, &dir);
}

#[test]
fn names_of_one_folder_are_one_place() {
    let dir = std::env::temp_dir().join("Master");
    let name = |p: &Path| p.display().to_string();
    let manifest = dir.join(format!("plant.{}", layout::EXT));
    assert_eq!(place(&name(&manifest)), place(&name(&dir)));
    assert_eq!(place(&format!("{}{}", name(&dir), std::path::MAIN_SEPARATOR)), place(&name(&dir)));
    assert_eq!(place(&name(&dir).to_uppercase()) == place(&name(&dir)), cfg!(windows));
    assert_ne!(place(&name(&dir.join("other"))), place(&name(&dir)));
}

/// Cancel in the status bar gives up a read: the next master is read, and the thread is told to stop.
#[test]
fn cancel_in_the_status_bar_gives_a_read_up() {
    let (mut app, ctx, dir, held) = app("cancel");
    frames(&mut app, &ctx);
    openecraft_panes::test_steps::click(&egui::Context::default(), tr("Cancel"), |ui| app.library_read_status(ui));
    assert!(app.library_reads.left.iter().all(|(_, job)| job.is_cancelled()) && app.library_reads.left.len() == 1);
    frames(&mut app, &ctx);
    assert_eq!((started(&held), app.library_reads.list.len()), (2, 1));
    answer(&held);
    frames(&mut app, &ctx);
    assert_eq!(shown(&app), Some(GENERAL));
    answer(&held);
    frames(&mut app, &ctx);
    assert!(has_block(&app.session.prj, "old") && app.library_reads.left.is_empty(), "nothing comes from what was given up");
    end(app, &dir);
}

#[test]
fn the_dialog_can_be_closed_while_its_folder_is_read() {
    let (mut app, ctx, dir, held) = app("cross");
    opened(&mut app, &ctx, &held);
    app.start_library_sync(&ctx, GENERAL, false);
    frames(&mut app, &ctx);
    answer(&held);
    frames(&mut app, &ctx);
    app.read_dialog_folder(&ctx, What::Send);
    frames(&mut app, &ctx);
    assert_eq!((shown(&app), started(&held)), (Some(GENERAL), 1));
    click_cross(&mut app, &ctx);
    frames(&mut app, &ctx);
    assert!(shown(&app).is_none() && app.library_reads.list.is_empty());
    assert!(app.library_reads.left.iter().all(|(_, job)| job.is_cancelled()) && app.library_reads.left.len() == 1);
    answer(&held);
    frames(&mut app, &ctx);
    assert!(shown(&app).is_none() && app.library_sync.send.is_none());
    end(app, &dir);
}

#[test]
fn a_master_not_trusted_is_asked_for_and_not_read() {
    let (mut app, ctx, dir, held) = app("untrusted");
    app.library_masters = MasterTrust::default();
    frames(&mut app, &ctx);
    assert_eq!((started(&held), app.library_reads.list.len(), app.library_masters.asking.len()), (0, 0, 2));
    app.start_library_sync(&ctx, GENERAL, false);
    frames(&mut app, &ctx);
    assert_eq!((started(&held), app.library_reads.list.len(), app.library_masters.asking.len()), (0, 0, 2));
    end(app, &dir);
}

/// The project changed while a dialog waited: its folder is read again as it is shown, so that what was withdrawn there
/// meanwhile does not come. Nothing is taken from the read before, also when the new one is given up or fails.
#[test]
fn a_dialog_that_waited_is_read_again_when_the_project_changed() {
    let (mut app, ctx, dir, held) = app("waited");
    opened(&mut app, &ctx, &held);
    for given_up in [false, true] {
        change_master(&dir, GENERAL, if given_up { "X 4" } else { "X 3" });
        for standard in [ACME, GENERAL] {
            app.start_library_sync(&ctx, standard, false);
            frames(&mut app, &ctx);
            answer(&held);
            frames(&mut app, &ctx);
        }
        assert_eq!((shown(&app), app.library_sync.waiting.len()), (Some(ACME), 1));
        change_master(&dir, GENERAL, "X");
        edit_copy(&mut app.session, "edit_library", |p| {
            p.symbols.push(UserSymbol { key: format!("user:own-{given_up}"), name: "Own".into(), ..Default::default() });
            Ok(())
        })
        .unwrap();
        app.close_library_sync(&ctx);
        frames(&mut app, &ctx);
        assert_eq!((shown(&app), takes_x(&app), started(&held)), (Some(GENERAL), Some(true), 1), "{given_up}");
        assert!(app.library_reads.list.iter().all(|r| r.what == What::Waited) && app.library_sync.error.is_none());
        if given_up {
            app.library_reads.drop_reads(|_| true);
            app.take_library_sync(&ctx);
            frames(&mut app, &ctx);
            answer(&held);
            frames(&mut app, &ctx);
            assert_eq!((symbol(&app.session.prj), started(&held)), ("X", 1), "read again for the click");
            std::fs::rename(dir.join(GENERAL), dir.join("away")).unwrap();
            answer(&held);
            frames(&mut app, &ctx);
            std::fs::rename(dir.join("away"), dir.join(GENERAL)).unwrap();
            assert!(app.library_sync.error.as_deref().is_some_and(|e| e != openecraft_panes::app::stale_list()));
            app.take_library_sync(&ctx);
            frames(&mut app, &ctx);
            assert_eq!((symbol(&app.session.prj), started(&held)), ("X", 1), "and again after the one that failed");
        }
        answer(&held);
        frames(&mut app, &ctx);
        let told = given_up.then(openecraft_panes::app::stale_list);
        assert_eq!((shown(&app), takes_x(&app), app.library_sync.error.as_deref()), (Some(GENERAL), None, told), "only a click is told");
        app.close_library_sync(&ctx);
        frames(&mut app, &ctx);
        assert!(shown(&app).is_none() && symbol(&app.session.prj) == "X");
    }
    end(app, &dir);
}

/// A dialog of another project that only waits, with none open, keeps none back, and nothing says so.
#[test]
fn a_dialog_that_only_waits_keeps_none_of_another_project_back() {
    let (mut app, ctx, dir, held) = app("only-waits");
    edit_copy(&mut app.session, "set_library_follow", |p| {
        p.standards.followed.clear();
        Ok(())
    })
    .unwrap();
    frames(&mut app, &ctx);
    answer(&held);
    frames(&mut app, &ctx);
    assert_eq!((shown(&app), app.library_sync.waiting.len(), started(&held)), (None, 1, 1), "General's master is still read");
    let mut second = Project::new_with_id();
    second.standards.masters.insert(GENERAL.into(), dir.join(ACME).display().to_string());
    app.open_project_window(second, None);
    let window = *app.projects.ids().last().unwrap();
    app.bring_to_front(window);
    frames(&mut app, &ctx);
    app.start_library_sync(&ctx, GENERAL, false);
    app.library_sync_of(MAIN);
    app.messages.clear();
    // The read as the window opened, which nobody wants any more, and the one asked for.
    for _ in 0..2 {
        answer(&held);
        frames(&mut app, &ctx);
    }
    assert_eq!((app.library_sync.project, shown(&app), app.library_syncs[&MAIN].waiting.len()), (window, Some(GENERAL), 1));
    assert!(app.messages.is_empty(), "{:?}", app.messages.iter().map(|m| &m.text).collect::<Vec<_>>());
    end(app, &dir);
}
