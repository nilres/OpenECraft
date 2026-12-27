use super::*;
use openecraft_core::model::Project;
use openecraft_core::store::{ProjectFolderStore, ProjectStore as _};

const DAMAGED: &str = "{\"id\": 1, \"na";

/// A project folder with a backup from before its last save, which named the first page "Later".
struct Plant {
    root: PathBuf,
    manifest: PathBuf,
    prj: Project,
}

impl Plant {
    fn new(tag: &str) -> Plant {
        let root = std::env::temp_dir().join(format!("openecraft-app-{}-repair-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let manifest = root.join("plant").join("Plant.oecproj");
        let mut prj = openecraft_core::sample::demo_project();
        prj.info.id = openecraft_core::uuid::v7();
        prj.info.name = "Repaired plant".into();
        ProjectFolderStore::create(&manifest, &prj).unwrap();
        let mut prj = ProjectFolderStore::open(&manifest).unwrap().load().unwrap().project;
        // The first save takes the backup of the day.
        prj.pages[0].name = "Later".into();
        ProjectFolderStore::open(&manifest).unwrap().save(&prj).unwrap();
        assert!(root.join("plant/backup.oecz").is_file());
        Plant { root, manifest, prj }
    }

    fn name(&self) -> String {
        self.manifest.display().to_string()
    }

    fn page(&self, i: usize) -> PathBuf {
        self.root.join("plant/pages").join(format!("{}.json", self.prj.pages[i].id))
    }

    /// The folder of the copies, if there is one.
    fn copies(&self) -> Option<PathBuf> {
        std::fs::read_dir(&self.root).unwrap().flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|e| e == "bak"))
    }
}

impl Drop for Plant {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn loaded(new_window: bool) -> AfterReading {
    AfterReading::Loaded { handle: None, bytes: Vec::new(), new_window, target: None }
}

/// Waits for the job of the repair.
fn wait(app: &mut App, ctx: &egui::Context) {
    let end = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while app.repairs.first().is_some_and(|r| matches!(r.step, Step::Planning(_) | Step::Applying { .. })) {
        assert!(std::time::Instant::now() < end, "the repair does not end");
        std::thread::sleep(std::time::Duration::from_millis(2));
        app.poll_repair(ctx);
    }
}

/// Opens the folder, which fails, and waits for the question.
fn ask(app: &mut App, ctx: &egui::Context, plant: &Plant, then: AfterReading) {
    app.read_folder(ctx, plant.name(), then);
    app.finish_reading(ctx);
    assert!(app.messages.last().is_some_and(|m| m.text.contains("could not be opened")));
    wait(app, ctx);
}

/// The texts the question shows.
fn shown(app: &mut App, ctx: &egui::Context) -> String {
    let input = || egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400., 1000.))), ..Default::default() };
    // The first frame of a modal only measures it.
    ctx.run_ui(input(), |ui| app.repair_window(ui.ctx())).drop_without_applying_deltas();
    let out = ctx.run_ui(input(), |ui| app.repair_window(ui.ctx()));
    fn collect(shape: &egui::Shape, text: &mut String) {
        match shape {
            egui::Shape::Text(t) => {
                text.push_str(t.galley.text());
                text.push('\n');
            }
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| collect(s, text)),
            _ => {}
        }
    }
    let mut text = String::new();
    out.shapes.iter().for_each(|s| collect(&s.shape, &mut text));
    out.drop_without_applying_deltas();
    text
}

fn escape() -> egui::RawInput {
    let esc = egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() };
    egui::RawInput { events: vec![esc], ..Default::default() }
}

/// Escape in the question.
fn press_escape(app: &mut App, ctx: &egui::Context) {
    ctx.run_ui(escape(), |ui| app.repair_window(ui.ctx())).drop_without_applying_deltas();
}

fn plan_of(app: &App) -> &Plan {
    match app.repairs.first().map(|r| &r.step) {
        Some(Step::Ask(plan)) => plan,
        _ => panic!("no plan is asked about: {:?}", app.messages.last().map(|m| (&m.text, &m.detail))),
    }
}

#[test]
fn a_damaged_folder_is_repaired_once_agreed_and_opens() {
    let plant = Plant::new("page");
    let (page, good) = (plant.page(1), std::fs::read(plant.page(1)).unwrap());
    std::fs::write(&page, DAMAGED).unwrap();
    let (mut app, ctx) = super::super::tests::demo_app();
    ask(&mut app, &ctx, &plant, loaded(false));
    // Asked, with nothing changed yet: the file, what becomes of it and where the copies go.
    let text = shown(&mut app, &ctx);
    let file = format!("pages/{}.json", plant.prj.pages[1].id);
    assert!(text.contains(&format!("{file}: Restored as it was last saved")), "{text}");
    assert!(text.contains("is copied beside the project folder first"), "{text}");
    assert_eq!(std::fs::read(&page).unwrap(), DAMAGED.as_bytes());
    assert_eq!(plant.copies(), None);

    app.agree_repair(&ctx);
    wait(&mut app, &ctx);
    assert!(app.repairs.is_empty());
    assert_eq!(std::fs::read(&page).unwrap(), good);
    assert_eq!(std::fs::read(plant.copies().unwrap().join(&file)).unwrap(), DAMAGED.as_bytes(), "the damaged file is kept");
    app.poll_loaded(&ctx);
    app.finish_reading(&ctx);
    assert_eq!(app.session.prj.info.name, "Repaired plant");
    assert_eq!(app.session.prj.pages[0].name, "Later", "a sound file newer than the backup stays");
    assert_eq!(app.session.file_name, Some(plant.name()));
}

#[test]
fn cancel_leaves_the_damaged_folder_as_it_is() {
    let plant = Plant::new("cancel");
    let good = std::fs::read_to_string(plant.page(0)).unwrap();
    let merged = format!("<<<<<<< HEAD\n{good}\n=======\n{good}\n>>>>>>> theirs\n");
    std::fs::write(plant.page(0), &merged).unwrap();
    let (mut app, ctx) = super::super::tests::demo_app();
    let before = app.session.prj.info.name.clone();
    ask(&mut app, &ctx, &plant, loaded(false));
    // The copy alone has the other side of the merge: said before the repair.
    assert!(shown(&mut app, &ctx).contains("Restored without the changes of the other side of the merge"));
    assert!(!complete(plan_of(&app)));
    press_escape(&mut app, &ctx);
    assert!(app.repairs.is_empty());
    assert_eq!(std::fs::read_to_string(plant.page(0)).unwrap(), merged);
    assert_eq!(plant.copies(), None);
    assert_eq!(app.session.prj.info.name, before);
}

#[test]
fn a_page_that_cannot_be_recovered_is_named_before_the_repair() {
    let mut plant = Plant::new("lost");
    let mut added = openecraft_core::model::Page::new(plant.prj.new_id(), "Added", "", openecraft_core::model::PageKind::Schematic);
    added.name = "Added".into();
    plant.prj.pages.push(added);
    ProjectFolderStore::open(&plant.manifest).unwrap().save(&plant.prj).unwrap();
    let last = plant.prj.pages.len() - 1;
    std::fs::write(plant.page(last), DAMAGED).unwrap();
    let (mut app, ctx) = super::super::tests::demo_app();
    ask(&mut app, &ctx, &plant, loaded(false));
    let text = shown(&mut app, &ctx);
    assert!(text.contains(&format!("pages/{}.json: Cannot be recovered", plant.prj.pages[last].id)), "{text}");
    assert!(text.contains("What cannot be recovered is missing"), "{text}");
    app.agree_repair(&ctx);
    wait(&mut app, &ctx);
    let kept = plant.copies().unwrap().join("pages").join(format!("{}.json", plant.prj.pages[last].id));
    assert_eq!(std::fs::read(kept).unwrap(), DAMAGED.as_bytes(), "what is left of the page is kept");
}

/// The editor with the copy of the last session of `plant`, whose company is `company`.
fn last_session(plant: &Plant, company: &str) -> (App, egui::Context) {
    let (mut app, ctx) = super::super::tests::demo_app();
    let mut prj = plant.prj.clone();
    prj.info.company = company.into();
    app.session = crate::session::Session::new(prj, None);
    app.session.file_name = Some(plant.name());
    (app, ctx)
}

#[test]
fn the_copy_of_the_last_session_stays_beside_a_project_repaired_with_losses() {
    let plant = Plant::new("reopened");
    let (mut app, ctx) = last_session(&plant, "");
    std::fs::write(plant.page(0), DAMAGED).unwrap();
    ask(&mut app, &ctx, &plant, AfterReading::Reopened { unsaved: false });
    let text = shown(&mut app, &ctx);
    assert!(text.contains("Restored, but later changes are missing"), "{text}");
    assert!(text.contains("The copy of the last session may hold changes"), "{text}");
    app.agree_repair(&ctx);
    wait(&mut app, &ctx);
    app.poll_loaded(&ctx);
    app.finish_reading(&ctx);
    assert!(app.discard.pending().is_none());
    let copy = app.session_of(MAIN).unwrap();
    assert_eq!(copy.prj.pages[0].name, "Later", "the only copy of the last change");
    assert!(copy.file_name.is_none() && copy.dirty());
    let repaired = app.session_of(*app.projects.ids().last().unwrap()).unwrap();
    assert_eq!(repaired.prj.info.name, "Repaired plant");
    assert_ne!(repaired.prj.pages[0].name, "Later");
}

#[test]
fn unsaved_changes_of_the_last_session_go_on_in_the_repaired_folder() {
    for (tag, unsaved, company) in [("unsaved", true, "Recovered"), ("untouched", false, "")] {
        // A folder of its own each: the backup of a day is taken once per path.
        let plant = Plant::new(tag);
        let (mut app, ctx) = last_session(&plant, company);
        std::fs::write(plant.page(1), DAMAGED).unwrap();
        ask(&mut app, &ctx, &plant, AfterReading::Reopened { unsaved });
        assert!(!shown(&mut app, &ctx).contains("The copy of the last session"));
        app.agree_repair(&ctx);
        wait(&mut app, &ctx);
        app.finish_reading(&ctx);
        assert_eq!(app.session.file_name, Some(plant.name()));
        assert!(app.discard.pending().is_none());
        app.session.commit(true);
        app.session.fold_now();
        assert!(!app.session.dirty());
        let stored = ProjectFolderStore::open(&plant.manifest).unwrap().load().unwrap().project;
        assert_eq!((stored.info.company.as_str(), stored.pages[0].name.as_str()), (if unsaved { company } else { plant.prj.info.company.as_str() }, "Later"));
    }
}

#[test]
fn a_copy_older_than_the_folder_and_edited_since_is_not_written_into_it() {
    let plant = Plant::new("older");
    let (mut app, ctx) = last_session(&plant, "");
    // A pull while the editor was closed changed the first page.
    let mut pulled = plant.prj.clone();
    pulled.pages[0].name = "Pulled".into();
    ProjectFolderStore::open(&plant.manifest).unwrap().save(&pulled).unwrap();
    std::fs::write(plant.page(1), DAMAGED).unwrap();
    ask(&mut app, &ctx, &plant, AfterReading::Reopened { unsaved: false });
    assert!(complete(plan_of(&app)));
    app.session.prj.test_edit().info.company = "Edited".into();
    app.session.commit(true);
    assert!(shown(&mut app, &ctx).contains("The copy of the last session may hold changes"));
    app.agree_repair(&ctx);
    wait(&mut app, &ctx);
    app.poll_loaded(&ctx);
    app.finish_reading(&ctx);
    let copy = app.session_of(MAIN).unwrap();
    assert_eq!((copy.prj.info.company.as_str(), copy.file_name.as_deref()), ("Edited", None));
    assert!(copy.dirty());
    let stored = ProjectFolderStore::open(&plant.manifest).unwrap().load().unwrap().project;
    assert_eq!((&stored.pages[0].name, &stored.info.company), (&"Pulled".to_string(), &plant.prj.info.company));
}

#[test]
fn a_repair_that_ends_while_a_close_is_asked_about_waits_for_the_answer() {
    let plant = Plant::new("closing");
    let (mut app, ctx) = last_session(&plant, "Recovered");
    std::fs::write(plant.page(1), DAMAGED).unwrap();
    ask(&mut app, &ctx, &plant, AfterReading::Reopened { unsaved: true });
    app.agree_repair(&ctx);
    app.request_replace(&ctx, Replace::Close { restart: false });
    assert!(app.discard.pending().is_some());
    let end = std::time::Instant::now() + std::time::Duration::from_secs(60);
    // A read can be refused while the file is renamed.
    while !std::fs::read(plant.page(1)).is_ok_and(|page| page != DAMAGED.as_bytes()) {
        assert!(std::time::Instant::now() < end, "the repair does not end");
        std::thread::sleep(std::time::Duration::from_millis(2));
        app.poll_repair(&ctx);
    }
    app.poll_repair(&ctx);
    assert!(app.session.file_name.is_none() && app.reading.is_none(), "a Save in the question asks for a place");
    app.discard_cancelled(&ctx);
    wait(&mut app, &ctx);
    app.finish_reading(&ctx);
    assert_eq!(app.session.file_name, Some(plant.name()));
    assert_eq!(app.session.prj.info.company, "Recovered");
}

#[test]
fn another_project_replaces_the_copy_of_the_last_session_only_after_a_question() {
    let plant = Plant::new("other");
    std::fs::write(plant.page(0), DAMAGED).unwrap();
    let file = plant.root.join("other.oec");
    std::fs::write(&file, openecraft_core::sample::demo_project().to_json()).unwrap();
    for cancelled in [false, true] {
        let (mut app, ctx) = last_session(&plant, "");
        app.read_folder(&ctx, plant.name(), AfterReading::Reopened { unsaved: false });
        app.finish_reading(&ctx);
        assert!(matches!(app.repairs[0].step, Step::Planning(_)));
        if cancelled {
            wait(&mut app, &ctx);
            press_escape(&mut app, &ctx);
            assert!(app.repairs.is_empty());
        }
        app.request_replace(&ctx, Replace::Path(file.display().to_string()));
        assert!(app.discard.pending().is_some(), "asked first, cancelled: {cancelled}");
        assert_eq!(app.session.prj.pages[0].name, "Later");
        // Agreed: the repaired folder does not take the place of the project chosen instead.
        let agreed = app.discard.discard().unwrap();
        app.perform(&ctx, agreed);
        app.poll_loaded(&ctx);
        assert_eq!(app.session.file_name, Some(file.display().to_string()));
        assert!(cancelled || app.repairs[0].then == Then::NewWindow);
    }
}

#[test]
fn a_second_damaged_folder_is_asked_about_after_the_first() {
    let (first, second) = (Plant::new("first"), Plant::new("second"));
    for plant in [&first, &second] {
        std::fs::write(plant.page(1), DAMAGED).unwrap();
    }
    let (mut app, ctx) = super::super::tests::demo_app();
    ask(&mut app, &ctx, &first, loaded(false));
    ask(&mut app, &ctx, &second, loaded(false));
    // The same folder again is asked about once.
    ask(&mut app, &ctx, &first, loaded(false));
    assert_eq!(app.repairs.iter().map(|r| r.name.clone()).collect::<Vec<_>>(), [first.name(), second.name()]);
    press_escape(&mut app, &ctx);
    wait(&mut app, &ctx);
    plan_of(&app);
    assert_eq!(app.repairs[0].name, second.name());
}

#[test]
fn escape_answers_the_question_about_unsaved_changes_alone() {
    let plant = Plant::new("escape");
    std::fs::write(plant.page(1), DAMAGED).unwrap();
    let (mut app, ctx) = super::super::tests::demo_app();
    ask(&mut app, &ctx, &plant, loaded(false));
    app.session.mark_unsaved();
    app.request_replace(&ctx, Replace::Close { restart: false });
    assert!(app.discard.pending().is_some());
    ctx.run_ui(escape(), |ui| app.windows(ui.ctx())).drop_without_applying_deltas();
    assert!(app.discard.pending().is_none());
    plan_of(&app);
}

#[test]
fn a_project_repaired_for_a_window_closed_meanwhile_opens_in_a_new_one() {
    let plant = Plant::new("window");
    std::fs::write(plant.page(1), DAMAGED).unwrap();
    let (mut app, ctx) = super::super::tests::demo_app();
    let main = app.session.prj.info.name.clone();
    ask(&mut app, &ctx, &plant, AfterReading::Loaded { handle: None, bytes: Vec::new(), new_window: false, target: Some(77) });
    app.agree_repair(&ctx);
    wait(&mut app, &ctx);
    app.poll_loaded(&ctx);
    app.finish_reading(&ctx);
    assert_eq!(app.session_of(MAIN).unwrap().prj.info.name, main);
    assert_eq!(app.project_label(*app.projects.ids().last().unwrap()), "Repaired plant");
}

#[test]
fn a_folder_this_editor_has_open_is_named_as_such() {
    let plant = Plant::new("here");
    let (mut app, ctx) = super::super::tests::demo_app();
    app.read_folder(&ctx, plant.name(), loaded(false));
    app.finish_reading(&ctx);
    app.offer_repair(&ctx, plant.name(), "damaged".into(), &loaded(true));
    assert!(shown(&mut app, &ctx).contains("This editor has the project open"));
}

#[test]
fn a_folder_open_in_another_program_is_left_alone_and_asked_about_again() {
    let plant = Plant::new("hosted");
    std::fs::write(plant.page(1), DAMAGED).unwrap();
    let (mut app, ctx) = super::super::tests::demo_app();
    // Opened by another program after the repair was planned.
    ask(&mut app, &ctx, &plant, loaded(false));
    plan_of(&app);
    let fs = openecraft_core::fsys::native();
    let host = fs.try_hold(&plant.root.join("plant").join(openecraft_core::store::local::LOCK_FILE)).unwrap().unwrap();
    app.agree_repair(&ctx);
    wait(&mut app, &ctx);
    let text = shown(&mut app, &ctx);
    assert!(text.contains("Another program has the project open") && text.contains("Try again"), "{text}");
    assert_eq!(std::fs::read(plant.page(1)).unwrap(), DAMAGED.as_bytes());
    assert_eq!(plant.copies(), None);
    // Still open there, then closed.
    app.agree_repair(&ctx);
    wait(&mut app, &ctx);
    assert!(matches!(app.repairs[0].step, Step::Blocked(_)));
    drop(host);
    app.agree_repair(&ctx);
    wait(&mut app, &ctx);
    plan_of(&app);
}

#[test]
fn a_folder_without_a_backup_is_told_and_nothing_is_asked() {
    let plant = Plant::new("no-backup");
    std::fs::remove_file(plant.root.join("plant/backup.oecz")).unwrap();
    std::fs::write(plant.page(1), DAMAGED).unwrap();
    let (mut app, ctx) = super::super::tests::demo_app();
    ask(&mut app, &ctx, &plant, loaded(false));
    assert!(app.repairs.is_empty());
    let told = app.messages.last().unwrap();
    assert!(told.text.contains("cannot be repaired from its backup") && told.detail.contains("has no backup"), "{} {}", told.text, told.detail);
}

#[test]
fn a_file_changed_since_the_question_stops_the_repair() {
    let plant = Plant::new("changed");
    std::fs::write(plant.page(1), DAMAGED).unwrap();
    let (mut app, ctx) = super::super::tests::demo_app();
    ask(&mut app, &ctx, &plant, loaded(true));
    assert_eq!(app.repairs[0].then, Then::NewWindow);
    std::fs::write(plant.page(1), "{\"by hand").unwrap();
    app.agree_repair(&ctx);
    wait(&mut app, &ctx);
    assert!(app.repairs.is_empty());
    assert!(app.messages.last().unwrap().text.contains("could not be repaired"));
    assert_eq!(std::fs::read_to_string(plant.page(1)).unwrap(), "{\"by hand");
    assert_eq!(plant.copies(), None);
}
