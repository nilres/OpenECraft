use super::*;
use crate::app::Replace;
use openecraft_core::model::Project;
use openecraft_core::store::{fold, ProjectFolderStore};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

const ALL: [Need; 11] = [Need::Reorganize, Need::Git, Need::Branches, Need::Library, Need::Import, Need::SaveAs, Need::Copy, Need::Copies, Need::Archive, Need::Read, Need::Open];

/// The app with a project folder on the disk, written by jobs on threads that start late.
fn app(tag: &str) -> (App, egui::Context, PathBuf, PathBuf) {
    let dir = std::env::temp_dir().join(format!("openecraft-after-files-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let file = dir.join("plant").join("plant.oecproj");
    ProjectFolderStore::create(&file, &openecraft_core::sample::demo_project()).unwrap();
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.autosave.use_store_for_test(openecraft_ui::io::Store::at(dir.join("store").display().to_string()));
    app.replace_project(openecraft_core::projects::read_path(&file).unwrap().0, Some(file.display().to_string()));
    app.closed = false;
    let start = |work: Box<dyn FnOnce() + Send>| {
        drop(std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            work();
        }));
    };
    app.session.set_runner(Some(openecraft_jobs::Runner::new(start, || {})));
    app.session.set_clock(|| 1);
    app.messages.clear();
    (app, ctx, dir, file)
}

fn on_disk(file: &Path) -> Project {
    openecraft_core::projects::peek_path(file).unwrap().0
}

fn page_on_disk(file: &Path) -> String {
    on_disk(file).pages[0].name.clone()
}

fn rename_page(app: &mut App, name: &str) {
    app.session.prj.test_edit().pages[0].name = name.into();
    app.session.commit(true);
}

/// Another program has the turn of the folder until this is dropped.
fn turn(file: &Path) -> fold::Turn {
    fold::turn(&openecraft_core::fsys::Native, file.parent().unwrap()).unwrap()
}

/// Frames until nothing waits any more.
fn until_done(app: &mut App, ctx: &egui::Context) {
    let start = Instant::now();
    while app.is_leaving() {
        assert!(start.elapsed() < Duration::from_secs(30), "waited in vain");
        app.go_on_leaving(ctx);
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn told(app: &App, text: &str) -> usize {
    app.messages.iter().filter(|m| m.text == text).count()
}

/// Notes in `seen` the name of the page on the disk when it runs.
fn note(app: &mut App, ctx: &egui::Context, need: Need, seen: &Rc<RefCell<Vec<String>>>, file: &Path) {
    let (seen, file) = (seen.clone(), file.to_path_buf());
    app.after_files(ctx, need, move |_, _| seen.borrow_mut().push(page_on_disk(&file)));
}

/// Another program writes the folder: the call returns at once whatever it is for, and it runs once, when the files have the edit.
#[test]
fn all_that_needs_the_files_waits_for_the_folder_beside_the_window() {
    let (mut app, ctx, dir, file) = app("all");
    let seen = Rc::new(RefCell::new(Vec::new()));
    for (i, need) in ALL.into_iter().enumerate() {
        let name = format!("Edit {i}");
        let held = turn(&file);
        rename_page(&mut app, &name);
        note(&mut app, &ctx, need, &seen, &file);
        for _ in 0..3 {
            app.go_on_leaving(&ctx);
        }
        assert!(seen.borrow().is_empty() && app.waits_for_files(need), "{need:?} waits");
        drop(held);
        until_done(&mut app, &ctx);
        assert_eq!(seen.take(), [name], "{need:?} runs once, with the edit in the files");
        assert!(!app.waits_for_files(need) && !app.session.is_left());
        // Nothing is left to write: it runs at once.
        note(&mut app, &ctx, need, &seen, &file);
        assert_eq!(seen.take().len(), 1, "{need:?}");
    }
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

/// What is edited while it waits is in the files too when it runs.
#[test]
fn an_edit_made_meanwhile_is_written_first() {
    let (mut app, ctx, dir, file) = app("meanwhile");
    let seen = Rc::new(RefCell::new(Vec::new()));
    let held = turn(&file);
    rename_page(&mut app, "First");
    note(&mut app, &ctx, Need::Git, &seen, &file);
    app.go_on_leaving(&ctx);
    rename_page(&mut app, "Meanwhile");
    drop(held);
    until_done(&mut app, &ctx);
    assert_eq!(seen.take(), ["Meanwhile"]);
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

/// In the order it was asked for, and what leaves the project after all of it; closing waits for no action of git.
#[test]
fn it_goes_in_order_and_before_the_project_is_left() {
    let (mut app, ctx, dir, file) = app("order");
    let order = Rc::new(RefCell::new(Vec::new()));
    let held = turn(&file);
    rename_page(&mut app, "Edited");
    for (n, need) in [Need::Git, Need::Copy].into_iter().enumerate() {
        let order = order.clone();
        app.after_files(&ctx, need, move |app, _| order.borrow_mut().push((n, app.session.prj.pages[0].name.clone())));
    }
    app.request_replace(&ctx, Replace::Project(Box::new(Project::new_default()), None));
    app.go_on_leaving(&ctx);
    assert!(order.borrow().is_empty() && app.session.file_name.is_some());
    drop(held);
    until_done(&mut app, &ctx);
    assert_eq!(order.take(), [(0, "Edited".to_string()), (1, "Edited".to_string())]);
    assert!(app.session.file_name.is_none(), "the project was left");
    app.replace_project(openecraft_core::projects::read_path(&file).unwrap().0, Some(file.display().to_string()));
    let held = turn(&file);
    rename_page(&mut app, "Closed");
    let ran = order.clone();
    app.after_files(&ctx, Need::Git, move |_, _| ran.borrow_mut().push((2, String::new())));
    app.request_replace(&ctx, Replace::Close { restart: false });
    app.go_on_leaving(&ctx);
    assert!(app.after_files.is_empty());
    assert_eq!(told(&app, tr("What waited for the files of the project was not done: the window closes")), 1);
    drop(held);
    until_done(&mut app, &ctx);
    assert!(order.borrow().is_empty() && app.shutdown.is_some());
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A copy asked for before the window closes is made; one that cannot be made keeps the window, which tells why.
#[test]
fn closing_waits_for_the_copies_and_stays_when_one_fails() {
    let (mut app, ctx, dir, file) = app("close-copy");
    std::fs::write(dir.join("blocked"), b"").unwrap();
    let c = crate::app::files::CopyProject { name: "Copy".into(), scope: openecraft_core::project_copy::Scope::Full };
    let copied = |dir: &Path| std::fs::read_dir(dir).unwrap().flatten().any(|e| e.file_name().to_string_lossy().starts_with("Copy"));
    for fails in [true, false] {
        let held = turn(&file);
        rename_page(&mut app, &format!("Edited {fails}"));
        let place = if fails { dir.join("blocked") } else { dir.clone() };
        app.write_copy(&ctx, &c, Some(place.join("Copy.oecproj").display().to_string()));
        app.request_replace(&ctx, Replace::Close { restart: false });
        app.go_on_leaving(&ctx);
        assert!(app.waits_for_files(Need::Copy) && app.shutdown.is_none(), "the window waits");
        app.messages.clear();
        drop(held);
        until_done(&mut app, &ctx);
        assert_eq!((app.shutdown.is_none(), copied(&dir)), (fails, !fails));
        assert_eq!(app.messages.iter().any(|m| m.level == crate::style::Level::Error), fails, "{:?}", app.messages.iter().map(|m| &m.text).collect::<Vec<_>>());
    }
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A project window is closed while its actions wait: a copy is made first, the rest is dropped and told, and none of it goes
/// to the next project, which gets the same number.
#[test]
fn what_waits_for_a_closed_window_never_goes_to_the_next_one() {
    use crate::dock::Pane;
    let (mut app, ctx, dir, file) = app("closed-window");
    let open = |app: &mut App| {
        app.open_project_window(Project::new_with_id(), None);
        *app.projects.ids().last().unwrap()
    };
    let window = open(&mut app);
    app.bring_to_front(window);
    app.session.mark_saved();
    let before = shown(&app.session);
    let held = turn(&file);
    app.with_project(crate::projects::MAIN, |app| rename_page(app, "Edited"));
    let ran = Rc::new(RefCell::new(Vec::new()));
    for need in [Need::Read, Need::Copies] {
        let ran = ran.clone();
        app.after_files(&ctx, need, move |app, _| ran.borrow_mut().push((need, app.current)));
    }
    app.bring_to_front(crate::projects::MAIN);
    app.shell.windows.remove(Pane::Project(window));
    app.close_orphans(&ctx);
    assert!(app.projects.ids().contains(&window) && ran.borrow().is_empty(), "the copy comes first");
    assert_eq!(told(&app, tr("What waited for the files of the project was not done: the window closes")), 1);
    drop(held);
    let start = Instant::now();
    while app.projects.ids().contains(&window) {
        assert!(start.elapsed() < Duration::from_secs(30), "waited in vain");
        app.go_on_leaving(&ctx);
        app.close_orphans(&ctx);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!((ran.take(), app.after_files.len()), (vec![(Need::Copies, window)], 0));
    assert_eq!(open(&mut app), window, "the number is given again");
    assert!(!still_shows(app.session_of(window).unwrap(), &(Some("gone".into()), before.1, before.2)));
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The project is the same one in its new file: what was asked for after the Save as is done there.
#[test]
fn what_waits_behind_a_save_as_is_done_in_the_new_file() {
    let (mut app, ctx, dir, file) = app("behind-save-as");
    let copy = dir.join("moved").join("moved.oecproj");
    let seen = Rc::new(RefCell::new(Vec::new()));
    let held = turn(&file);
    rename_page(&mut app, "Edited");
    let path = copy.display().to_string();
    app.after_files(&ctx, Need::SaveAs, move |app, _| {
        assert!(app.write_beside(&path, None));
        assert!(app.session.finish_save_as());
    });
    note(&mut app, &ctx, Need::Import, &seen, &copy);
    note(&mut app, &ctx, Need::Copy, &seen, &copy);
    // A second Save as meanwhile is refused, without a dialog.
    app.save(&ctx, true);
    assert_eq!((app.after_files.len(), told(&app, tr("The project is being saved."))), (3, 1));
    drop(held);
    until_done(&mut app, &ctx);
    assert_eq!(app.session.file_name.as_deref(), copy.to_str());
    assert_eq!(seen.take(), ["Edited", "Edited"]);
    assert_eq!(told(&app, tr("What waited for the files of the project was not done: another project or branch is shown there now")), 0);
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The one Branches pane shows another project by the time the merge stops on conflicts, and the new branch is made.
#[test]
fn a_merge_that_waited_asks_in_the_project_it_was_asked_for() {
    use crate::app::branches_ui::{Act, BranchesOut};
    let (mut app, ctx, dir, file) = app("merge-behind");
    app.session.create_branch("b").unwrap();
    app.switch_branch(&ctx, Some("b")).unwrap();
    rename_page(&mut app, "Branch");
    app.switch_branch(&ctx, None).unwrap();
    app.open_project_window(Project::new_with_id(), None);
    let (main, other) = (crate::projects::MAIN, *app.projects.ids().last().unwrap());
    app.bring_to_front(main);
    let held = turn(&file);
    rename_page(&mut app, "Main");
    for act in [Act::Create("c".into(), None), Act::Merge("b".into())] {
        app.branches_asked(&ctx, BranchesOut { act: Some(act), ..Default::default() });
    }
    assert!(app.waits_for_files(Need::Branches));
    app.bring_to_front(other);
    drop(held);
    until_done(&mut app, &ctx);
    assert_eq!(app.current, other);
    let session = app.session_of(main).unwrap();
    assert!(session.branch_names().contains(&"c".to_string()) && session.prj.pages[0].name == "Main");
    assert!(app.branches_ui.conflicts.is_some(), "kept for the pane of that project");
    assert!(app.messages.iter().any(|m| m.level == crate::style::Level::Warning && m.text.contains("Project branches")), "{:?}", app.messages.iter().map(|m| &m.text).collect::<Vec<_>>());
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Another project is shown by then: it is not done to that one, and told.
#[test]
fn it_is_dropped_with_a_message_when_the_project_is_gone() {
    let (mut app, ctx, dir, file) = app("gone");
    let seen = Rc::new(RefCell::new(Vec::new()));
    let held = turn(&file);
    rename_page(&mut app, "Edited");
    note(&mut app, &ctx, Need::Git, &seen, &file);
    drop(held);
    app.replace_project(Project::new_default(), None);
    until_done(&mut app, &ctx);
    assert!(seen.borrow().is_empty());
    assert_eq!(told(&app, tr("What waited for the files of the project was not done: another project or branch is shown there now")), 1);
    // Cancel in the status bar takes it back without a word.
    app.replace_project(openecraft_core::projects::read_path(&file).unwrap().0, Some(file.display().to_string()));
    app.messages.clear();
    let held = turn(&file);
    rename_page(&mut app, "Taken back");
    note(&mut app, &ctx, Need::Git, &seen, &file);
    assert!(app.is_waiting());
    app.take_back();
    drop(held);
    app.session.finish_fold();
    app.go_on_leaving(&ctx);
    assert!(seen.borrow().is_empty() && app.messages.is_empty() && !app.is_waiting());
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The folder cannot be written: what waits is not kept for ever, and refuses with the reason.
#[test]
fn a_fold_that_fails_ends_the_wait() {
    let (mut app, ctx, dir, file) = app("fails");
    let blocked = file.with_file_name(fold::DIR);
    let _ = std::fs::remove_dir_all(&blocked);
    std::fs::write(&blocked, b"").unwrap();
    rename_page(&mut app, "Kept here");
    app.start_reorganize(&ctx);
    until_done(&mut app, &ctx);
    assert!(app.jobs.is_empty() && app.messages.iter().any(|m| m.level == crate::style::Level::Error));
    assert_eq!(app.session.prj.pages[0].name, "Kept here");
    std::fs::remove_file(&blocked).unwrap();
    app.session.set_clock(|| 1_000_000);
    app.start_reorganize(&ctx);
    until_done(&mut app, &ctx);
    assert_eq!(app.jobs.len(), 1);
    while !app.jobs.is_empty() {
        app.poll_jobs(&ctx);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(page_on_disk(&file), "Kept here");
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The callers: a copy and an import are made, and a branch is shown, once the folder is written.
#[test]
fn a_copy_an_import_and_the_switch_to_a_branch_wait() {
    use openecraft_core::forms::{Form, FormLibrary};
    let (mut app, ctx, dir, file) = app("callers");
    app.session.create_branch("b").unwrap();
    let held = turn(&file);
    rename_page(&mut app, "Edited");
    let copy = dir.join("Copy.oecproj");
    let c = crate::app::files::CopyProject { name: "Copy".into(), scope: openecraft_core::project_copy::Scope::Full };
    app.write_copy(&ctx, &c, Some(copy.display().to_string()));
    let library = FormLibrary { title_blocks: vec![Form { name: "Waits".into(), items: Vec::new() }], ..Default::default() };
    app.parts_actions(&ctx, vec![crate::parts_ui::PartsAction::ImportForms(serde_json::to_string(&library).unwrap())]);
    app.branches_asked(&ctx, crate::app::branches_ui::BranchesOut { switch: Some(Some("b".into())), ..Default::default() });
    app.go_on_leaving(&ctx);
    let imported = |prj: &Project| prj.forms.title_blocks.iter().any(|f| f.name == "Waits");
    let copied = || std::fs::read_dir(&dir).unwrap().flatten().any(|e| e.file_name().to_string_lossy().starts_with("Copy"));
    assert!(!copied() && !imported(&app.session.prj) && app.session.branch_name().is_none());
    assert!(app.waits_for_files(Need::Copy) && app.waits_for_files(Need::Import) && app.waits_for_files(Need::Branches));
    drop(held);
    until_done(&mut app, &ctx);
    assert_eq!(app.session.branch_name(), Some("b"));
    let files = on_disk(&file);
    assert!(imported(&files) && files.pages[0].name == "Edited", "the project was left with all its edits");
    let errors: Vec<&str> = app.messages.iter().filter(|m| m.level == crate::style::Level::Error).map(|m| m.text.as_str()).collect();
    assert!(errors.is_empty(), "{errors:?}");
    assert!(copied());
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}
