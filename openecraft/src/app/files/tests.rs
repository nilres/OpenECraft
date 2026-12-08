use super::*;
// uses of the module

/// The editor with the demo project open on its second page.
fn app() -> (App, egui::Context) {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.session = crate::session::Session::new(openecraft_core::sample::demo_project(), None);
    app.closed = false;
    app.session.analysis = openecraft_analysis::builtin_analysis(&app.session.prj);
    app.session.page = 1;
    (app, ctx)
}

fn layouts(dxf: &str) -> usize {
    dxf.matches("AcDbLayout").count()
}

#[test]
fn sheets_of_all_pages_from_the_export_form() {
    let (mut app, ctx) = app();
    let e = app.plugins.exporter("dxf").cloned().unwrap();
    app.run_exporter(&ctx, &e, None);
    let (e, lang, mut texts) = app.export_form.take().expect("the form of the DXF export");
    let current = app.session.prj.pages[1].name.clone();
    let field = |name: &str| e.params.iter().position(|p| p.name == name).unwrap();
    assert_eq!(texts[field("page")], current, "the form starts with the current page");
    // Sheets with the page cleared: every page in one drawing.
    texts[field("page")].clear();
    texts[field("sheets")] = "true".into();
    let (name, args) = app.export_form_args(&e, lang.as_deref(), &texts).unwrap();
    assert!(!args.contains_key("page") && !name.contains("_page_"), "{name} {args:?}");
    let run = |args: &Map<String, serde_json::Value>| match (e.run)(&app.session.prj, &app.session.analysis, &Args(args)).unwrap() {
        openecraft_api::Export::Text(t) => t,
        openecraft_api::Export::Binary(_) => panic!("DXF is text"),
    };
    let all = run(&args);
    let pages: Vec<usize> = (0..app.session.prj.pages.len()).collect();
    assert_eq!(layouts(&all), layouts(&openecraft_dwg::dwg::sheets_dxf(&app.session.prj, &app.session.analysis, &pages, true).unwrap()));
    // With the page kept, that page alone, named in the file name.
    texts[field("page")] = current.clone();
    let (name, args) = app.export_form_args(&e, lang.as_deref(), &texts).unwrap();
    assert_eq!(args["page"], current.as_str());
    assert!(name.ends_with(&format!("_page_{current}.dxf")), "{name}");
    assert!(layouts(&run(&args)) < layouts(&all));
    // Without the form the current page is exported as before.
    let (name, args) = app.export_args(&e, None, Map::new(), true);
    assert_eq!(args["page"], current.as_str());
    assert!(name.contains("_page_"));
}

#[test]
fn opening_a_newer_project_keeps_the_open_one() {
    use openecraft_core::model::FORMAT;
    let (mut app, ctx) = app();
    app.session.file_name = Some("open.oec".into());
    let prj = openecraft_core::sample::demo_project();
    let text = prj.to_json().replacen(&format!("\"format\": {FORMAT},"), &format!("\"format\": {},", FORMAT + 1), 1);
    // A project file, and a folder picked in the browser.
    let folder: Vec<(String, Vec<u8>)> = openecraft_core::storage::split(&prj).unwrap().into_iter()
        .map(|(name, content)| {
            if name != openecraft_core::storage::INDEX {
                return (format!("plant/{name}"), content);
            }
            let mut index: serde_json::Value = serde_json::from_slice(&content).unwrap();
            index["project"]["format"] = (FORMAT + 1).into();
            ("plant/plant.oecp".into(), serde_json::to_vec(&index).unwrap())
        })
        .collect();
    for (name, bytes, folder) in [("newer.oec", text.into_bytes(), None), ("plant.oecp", Vec::new(), Some(folder))] {
        let mut loaded = Loaded { purpose: Purpose::Project, name: name.into(), bytes, folder, handle: None };
        let pages = app.session.prj.pages.len();
        app.open_loaded_project(&ctx, &mut loaded, false);
        assert_eq!(app.session.prj.pages.len(), pages, "{name}");
        assert_eq!(app.session.file_name.as_deref(), Some("open.oec"), "{name}");
        assert!(!app.editor.read_only, "{name}");
        let message = app.messages.last().unwrap();
        assert!(message.level == crate::style::Level::Error && message.detail.contains("newer version"), "{name}: {}", message.detail);
        app.messages.clear();
    }
}

/// A project file of format 0.
const OLD: &str = r#"{ "info": { "name": "Old" }, "pages": [], "next_id": 1 }"#;

/// A folder of its own for the test with the project file `<stem>.oec` of format 0 in it.
fn older_file(test: &str, stem: &str) -> (std::path::PathBuf, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("openecraft-upgrade-{test}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join(format!("{stem}.oec"));
    std::fs::write(&file, OLD).unwrap();
    (dir, file)
}

fn load(file: &std::path::Path, purpose: Purpose) -> Loaded {
    Loaded { purpose, name: file.display().to_string(), bytes: std::fs::read(file).unwrap(), folder: None, handle: None }
}

#[test]
fn an_older_project_opens_only_after_the_upgrade_is_agreed() {
    let (dir, file) = older_file("agree", "old");
    let backup = dir.join("old.oec.format0.bak");
    let (mut app, ctx) = app();
    app.session.file_name = Some("open.oec".into());
    let name = app.session.prj.info.name.clone();
    // Cancel: the open project, its file and the older file stay as they were, no copy is made.
    app.open_loaded_project(&ctx, &mut load(&file, Purpose::Project), false);
    let up = app.upgrade.discard().expect("the question waits");
    assert!(up.question.contains("old.oec.format0.bak"), "{}", up.question);
    (up.decline)(&mut app);
    assert_eq!((app.session.prj.info.name.as_str(), app.session.file_name.as_deref()), (name.as_str(), Some("open.oec")));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), OLD);
    assert!(!backup.exists());
    // Upgrade: the original as it was read is kept beside it, then the project opens, even
    // when the file changed while the question waited.
    app.open_loaded_project(&ctx, &mut load(&file, Purpose::Project), false);
    std::fs::write(&file, "changed meanwhile").unwrap();
    let up = app.upgrade.discard().unwrap();
    app.messages.clear();
    app.agree_upgrade(&ctx, up);
    assert_eq!(app.messages.len(), 1, "one message: {:?}", app.messages.iter().map(|m| &m.text).collect::<Vec<_>>());
    assert_eq!(app.session.prj.info.name, "Old");
    assert_eq!(app.session.file_name.as_deref(), Some(file.display().to_string().as_str()));
    assert_eq!(std::fs::read_to_string(&backup).unwrap(), OLD);
    // A project of the current format opens without the question.
    let current = dir.join("current.oec");
    std::fs::write(&current, openecraft_core::sample::demo_project().to_json()).unwrap();
    app.messages.clear();
    app.open_loaded_project(&ctx, &mut load(&current, Purpose::Project), false);
    assert!(app.upgrade.pending().is_none());
    assert_eq!(app.messages.iter().map(|m| m.text.as_str()).collect::<Vec<_>>(), ["Opened current.oec"]);
    assert_eq!(app.session.file_name.as_deref(), Some(current.display().to_string().as_str()));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_window_of_an_older_project_opens_after_the_upgrade() {
    let (dir, file) = older_file("window", "old");
    let (mut app, ctx) = app();
    let windows = app.parked.len();
    app.open_loaded_project(&ctx, &mut load(&file, Purpose::ProjectInWindow), true);
    assert_eq!(app.parked.len(), windows);
    let up = app.upgrade.discard().unwrap();
    app.agree_upgrade(&ctx, up);
    assert_eq!(app.parked.len(), windows + 1);
    assert!(dir.join("old.oec.format0.bak").is_file());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_older_project_whose_original_cannot_be_kept_is_not_opened() {
    // The name of the copy is longer than file systems allow (255 characters).
    let (dir, file) = older_file("fail", &"x".repeat(243));
    let (mut app, ctx) = app();
    app.session.file_name = Some("open.oec".into());
    let pages = app.session.prj.pages.len();
    app.open_loaded_project(&ctx, &mut load(&file, Purpose::Project), false);
    let up = app.upgrade.discard().unwrap();
    app.agree_upgrade(&ctx, up);
    assert_eq!((app.session.prj.pages.len(), app.session.file_name.as_deref()), (pages, Some("open.oec")));
    assert!(app.messages.last().is_some_and(|m| m.level == crate::style::Level::Error), "{:?}", app.messages.last().map(|m| &m.text));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), OLD);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_picked_folder_of_an_older_format_asks_and_keeps_no_copy() {
    let folder: Vec<(String, Vec<u8>)> = openecraft_core::storage::split(&openecraft_core::sample::demo_project()).unwrap().into_iter()
        .map(|(name, content)| {
            if name != openecraft_core::storage::INDEX {
                return (format!("plant/{name}"), content);
            }
            let mut index: serde_json::Value = serde_json::from_slice(&content).unwrap();
            index["project"]["format"] = 2.into();
            ("plant/plant.oecp".into(), serde_json::to_vec(&index).unwrap())
        })
        .collect();
    let (mut app, ctx) = app();
    app.session.file_name = Some("open.oec".into());
    let mut loaded = Loaded { purpose: Purpose::Project, name: "plant.oecp".into(), bytes: Vec::new(), folder: Some(folder), handle: None };
    app.open_loaded_project(&ctx, &mut loaded, false);
    let up = app.upgrade.discard().expect("the question waits");
    assert!(matches!(up.keep, Keep::Stays) && up.conv.from == 2);
    assert_eq!(app.session.file_name.as_deref(), Some("open.oec"));
    app.agree_upgrade(&ctx, up);
    assert_eq!(app.session.file_name, None, "saving downloads a project file");
}

#[test]
fn an_older_project_with_a_backup_of_another_original_keeps_its_own() {
    let (dir, file) = older_file("other-backup", "old");
    std::fs::write(dir.join("old.oec.format0.bak"), "the first original").unwrap();
    let (mut app, ctx) = app();
    app.open_loaded_project(&ctx, &mut load(&file, Purpose::Project), false);
    let up = app.upgrade.discard().unwrap();
    assert!(up.question.contains("old.oec.format0.1.bak"), "{}", up.question);
    app.agree_upgrade(&ctx, up);
    assert_eq!(std::fs::read_to_string(dir.join("old.oec.format0.bak")).unwrap(), "the first original");
    assert_eq!(std::fs::read_to_string(dir.join("old.oec.format0.1.bak")).unwrap(), OLD);
    // The same original again: its backup is kept once.
    app.open_loaded_project(&ctx, &mut load(&file, Purpose::Project), false);
    let up = app.upgrade.discard().unwrap();
    assert!(up.question.contains("old.oec.format0.1.bak"), "{}", up.question);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A file dropped onto the window, as the desktop hands it over.
#[derive(Debug)]
struct Dropped(std::path::PathBuf);

impl egui::DroppedFile for Dropped {
    fn path(&self) -> &std::path::Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        std::fs::read(&self.0).map_err(|e| e.to_string())
    }
}

fn dropped(path: std::path::PathBuf) -> egui::DroppedFileHandle {
    std::sync::Arc::new(Dropped(path))
}

#[test]
fn a_project_file_or_folder_dropped_onto_the_window_opens() {
    let dir = std::env::temp_dir().join(format!("openecraft-drop-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut prj = openecraft_core::sample::demo_project();
    prj.info.name = "Dropped file".into();
    let file = dir.join("dropped.oec");
    std::fs::write(&file, prj.to_json()).unwrap();
    prj.info.name = "Dropped folder".into();
    let manifest = dir.join("folder").join("Dropped.oecproj");
    openecraft_core::store::ProjectFolderStore::create(&manifest, &prj).unwrap();
    std::fs::write(dir.join("notes.txt"), "x").unwrap();

    let (mut app, ctx) = app();
    // Other files are named, the project stays.
    app.open_dropped(&ctx, vec![dropped(dir.join("notes.txt"))]);
    app.poll_loaded(&ctx);
    assert_ne!(app.session.prj.info.name, "Dropped file");
    assert!(app.messages.last().unwrap().text.contains("notes.txt"));
    // The first project among the dropped files opens.
    app.open_dropped(&ctx, vec![dropped(dir.join("notes.txt")), dropped(file.clone())]);
    app.poll_loaded(&ctx);
    assert_eq!(app.session.prj.info.name, "Dropped file");
    assert_eq!(app.session.file_name.as_deref(), Some(file.display().to_string().as_str()));
    // A dropped folder opens the project folder in it.
    app.open_dropped(&ctx, vec![dropped(dir.join("folder"))]);
    app.poll_loaded(&ctx);
    assert_eq!(app.session.prj.info.name, "Dropped folder");
    assert_eq!(app.session.file_name.as_deref(), Some(manifest.display().to_string().as_str()));

    // With unsaved changes the question comes first.
    let (mut app, ctx) = self::app();
    app.session.prj.legacy_mut().info.company = "Changed".into();
    app.session.commit(true);
    assert!(app.session.dirty());
    app.open_dropped(&ctx, vec![dropped(file.clone())]);
    assert!(matches!(app.discard.pending(), Some(Replace::Dropped(..))));
    assert_eq!(app.session.prj.info.company, "Changed");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_copy_dialog_offers_four_scopes_and_refuses_forbidden_names() {
    use openecraft_core::project_copy::Scope;
    let (mut app, ctx) = app();
    app.run(&ctx, Cmd::CopyProject);
    let mut c = app.copy_project.clone().expect("the dialog opens");
    assert_eq!((c.name.as_str(), c.scope), ("Demo conveyor copy", Scope::Full));
    assert_eq!(Scope::ALL.len(), 4);
    assert!(c.problem().is_none());
    c.name = "Line <4>".into();
    let problem = c.problem().expect("refused");
    assert!(problem.ends_with("< >"), "{problem}");
    assert!(c.copy(&app.session.prj).is_err());

    // The copy holds only what the scope takes; the open project stays.
    let dir = std::env::temp_dir().join(format!("openecraft-copy-dialog-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let before = app.session.prj.clone();
    for scope in Scope::ALL {
        c = CopyProject { name: format!("Copy {}", scope.key()), scope };
        let path = dir.join(c.file_name("oec"));
        app.write_copy(&ctx, &c, Some(path.display().to_string()));
        let (copy, _, _) = openecraft_core::projects::read_path(&path).unwrap();
        assert_eq!(copy.info.name, c.name);
        assert!(copy.pages.iter().all(|p| scope.keeps(p.kind)) || scope == Scope::HeaderOnly, "{scope:?}");
        let expected = openecraft_core::project_copy::copy(&before, scope).pages.len();
        assert_eq!(copy.pages.len(), expected, "{scope:?}");
    }
    assert!(app.messages.last().unwrap().text.contains("Copy interactive.oec"));
    // A project folder goes into a folder of its own.
    c.name = "Folder copy".into();
    app.write_copy(&ctx, &c, Some(dir.join("Folder copy.oecproj").display().to_string()));
    assert!(dir.join("Folder copy.oecproj").is_file() || dir.join("Folder copy").join("Folder copy.oecproj").is_file());
    assert_eq!(app.session.prj, before);
    let _ = std::fs::remove_dir_all(&dir);
}
