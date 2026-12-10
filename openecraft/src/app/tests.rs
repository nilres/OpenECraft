use super::*;
// uses of the module
use eframe::Storage as _;

#[test]
fn tablet_mode_of_a_wiring_start_is_not_stored() {
    let mut shell = ShellState { tablet_once: true, ..Default::default() };
    assert!(shell.tablet());
    let stored: ShellState = serde_json::from_str(&serde_json::to_string(&shell).unwrap()).unwrap();
    assert!(!stored.tablet(), "the next normal start has no tablet mode");
    // Switching it off ends it for the session too; switching it on is stored.
    shell.set_tablet(false);
    assert!(!shell.tablet());
    shell.set_tablet(true);
    let stored: ShellState = serde_json::from_str(&serde_json::to_string(&shell).unwrap()).unwrap();
    assert!(stored.tablet());
}

#[test]
fn a_closed_project_is_stored_with_the_shell() {
    let shell = ShellState { closed: true, ..Default::default() };
    let stored: ShellState = serde_json::from_str(&serde_json::to_string(&shell).unwrap()).unwrap();
    assert!(stored.closed);
    let old: ShellState = serde_json::from_str("{}").unwrap();
    assert!(!old.closed, "stores written before have a project open");
}

#[test]
fn the_last_page_is_stored_with_the_shell() {
    let shell = ShellState { last_page: 42, ..Default::default() };
    let stored: ShellState = serde_json::from_str(&serde_json::to_string(&shell).unwrap()).unwrap();
    assert_eq!(stored.last_page, 42);
    let old: ShellState = serde_json::from_str(r#"{"startup": "ReopenLast", "startup_migrated": true}"#).unwrap();
    assert_eq!(old.last_page, 0, "stores written before name no page: the project opens as before");
    assert_eq!(old.startup, crate::startup::Startup::ReopenLast);
}

/// The editor at its start with the demo project restored from `file`, the last session
/// ended on its last page; the start runs with the user level `user`.
fn started(file: Option<String>, unsaved: bool, user: &[(&str, &str)]) -> App {
    started_with(file, unsaved, user, None, crate::startup::Startup::ReopenLast)
}

/// As [`started`], the editor started with the file `arg` of the command line and the
/// choice `startup` of Settings › On startup.
fn started_with(file: Option<String>, unsaved: bool, user: &[(&str, &str)], arg: Option<String>, startup: crate::startup::Startup) -> App {
    use openecraft_core::settings;
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx));
    app.session = crate::session::Session::new(openecraft_core::sample::demo_project(), file);
    app.closed = false;
    if unsaved {
        app.session.mark_unsaved();
    }
    app.shell.startup = startup;
    app.shell.last_page = app.session.prj.pages.last().unwrap().id;
    // As `App::new` asks it for the restored file.
    app.gone_at_start = app.restored_gone();
    let levels = settings::Levels { user: user.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(), ..Default::default() };
    settings::with_levels(levels, || app.open_first(arg, false));
    app
}

fn start_dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("openecraft-start-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // A folder that holds something: an empty one may be a mount point that is not mounted.
    std::fs::write(dir.join("other.txt"), "").unwrap();
    dir
}

#[test]
fn the_reopened_project_shows_the_page_of_the_last_session_with_the_setting_on() {
    let dir = start_dir("page");
    let file = dir.join("plant.oec");
    std::fs::write(&file, "kept").unwrap();
    let file = file.display().to_string();
    let on = started(Some(file.clone()), false, &[(openecraft_core::settings::REOPEN_PAGE, "true")]);
    assert_eq!(on.session.page, on.session.prj.pages.len() - 1);
    assert!(!on.closed && on.session.file_name.as_deref() == Some(file.as_str()));
    let off = started(Some(file), false, &[]);
    assert_ne!(off.session.page, off.session.prj.pages.len() - 1, "without the setting the project opens as before");
    assert!(!off.closed);
}

#[test]
fn the_page_of_the_last_session_is_not_shown_in_another_project() {
    use crate::startup::Target;
    let dir = start_dir("other");
    let file = dir.join("plant.oec");
    std::fs::write(&file, "kept").unwrap();
    let file = file.display().to_string();
    let mut app = started(Some(file.clone()), false, &[(openecraft_core::settings::REOPEN_PAGE, "true")]);
    // It waits for the project of the last session (an upgrade, say) and no other.
    assert_eq!(app.pending_page.as_ref().map(|p| &p.of), Some(&Target::File(file.clone())));
    assert_eq!(app.take_pending_page(&Target::File(dir.join("other.oec").display().to_string())), None);
    assert!(app.pending_page.is_none(), "another project opened: dropped");
    // Any other project that replaces it drops it too.
    let mut app = started(Some(file.clone()), false, &[(openecraft_core::settings::REOPEN_PAGE, "true")]);
    app.replace_project(openecraft_core::sample::demo_project(), None);
    assert!(app.pending_page.is_none());
}

#[test]
fn a_gone_project_folder_is_let_go_whichever_way_the_editor_starts() {
    let dir = start_dir("folder");
    let manifest = dir.join("Plant.oecproj").join("Plant.oecproj").display().to_string();
    assert!(is_gone(&manifest), "the folder of the project is not there, the one it was in is");
    // Started with another file: the unsaved changes are detached, so Save does not make the folder again.
    let other = dir.join("broken.oec").display().to_string();
    let app = started_with(Some(manifest.clone()), true, &[], Some(other.clone()), crate::startup::Startup::ReopenLast);
    assert!(app.session.file_name.is_none() && app.session.dirty());
    assert!(app.messages.iter().any(|m| m.text.contains("unsaved changes stay open")));
    // Without unsaved changes another project opens: the warning says only that it is gone.
    let app = started_with(Some(manifest.clone()), false, &[], Some(other), crate::startup::Startup::ReopenLast);
    let told = app.messages.last().expect("a warning");
    assert!(told.text.ends_with("of the last session is gone.") && told.detail == manifest, "{}", told.text);
}

#[test]
fn a_gone_specific_project_of_the_start_is_not_opened_again() {
    use crate::startup::{Startup, Target};
    let dir = start_dir("specific");
    let file = dir.join("plant.oec").display().to_string();
    let specific = Startup::Project(Target::File(file.clone()));
    // Unsaved changes stay open, detached: no discard question for a file that is not there.
    let app = started_with(Some(file.clone()), true, &[], None, specific.clone());
    assert!(app.discard.pending().is_none(), "no discard question");
    assert!(!app.closed && app.session.file_name.is_none() && app.session.dirty());
    assert!(app.messages.last().is_some_and(|m| m.text.contains("unsaved changes stay open")));
    // Without them the editor starts without a project and tries no open.
    let app = started_with(Some(file), false, &[], None, specific);
    assert!(app.closed && app.discard.pending().is_none());
    assert!(app.messages.last().is_some_and(|m| m.text.contains("starts without a project")));
}

#[test]
fn a_project_on_a_missing_drive_is_kept() {
    // A file at the root of a drive letter no volume has: only the check of the root keeps it.
    let free = ('D'..='Z').rev().map(|c| format!(r"{c}:\")).find(|d| cfg!(windows) && std::path::Path::new(d).try_exists().is_ok_and(|t| !t));
    let Some(drive) = free else { return };
    let path = format!("{drive}plant.oec");
    assert!(!is_gone(&path), "{path}");
    let app = started(Some(path.clone()), false, &[]);
    assert!(!app.closed && app.session.file_name.as_deref() == Some(path.as_str()));
}

#[test]
fn a_file_in_an_empty_folder_is_kept() {
    // An unmounted mount point stays an empty folder.
    let dir = start_dir("mount");
    let mount = dir.join("nas");
    std::fs::create_dir_all(&mount).unwrap();
    let path = mount.join("plant.oec").display().to_string();
    assert!(!is_gone(&path), "{path}");
    let app = started(Some(path.clone()), false, &[]);
    assert!(!app.closed && app.session.file_name.as_deref() == Some(path.as_str()));
}

#[test]
fn a_restored_project_whose_file_is_gone_is_told() {
    let dir = start_dir("gone");
    for name in ["plant.oec", "Plant.oecproj", &format!("plant.{}", crate::io::INDEX_EXT)] {
        let path = dir.join(name).display().to_string();
        assert!(is_gone(&path), "{name}");
        // Without unsaved changes the editor starts without a project.
        let app = started(Some(path.clone()), false, &[]);
        assert!(app.closed, "{name}");
        let told = app.messages.last().expect("a warning");
        assert!(matches!(told.level, crate::style::Level::Warning) && told.text.contains("starts without a project"), "{}", told.text);
        // Unsaved changes stay open, detached from the file.
        let app = started(Some(path.clone()), true, &[]);
        assert!(!app.closed && app.session.file_name.is_none() && app.session.dirty(), "{name}");
        assert!(app.messages.last().is_some_and(|m| m.text.contains("unsaved changes stay open")));
    }
    // A file that is there, and a relative path, are not taken for gone.
    std::fs::write(dir.join("there.oec"), "x").unwrap();
    assert!(!is_gone(&dir.join("there.oec").display().to_string()));
    assert!(!is_gone("plant.oec"));
}

#[test]
fn the_unsaved_state_is_stored_with_the_shell() {
    let shell = ShellState { dirty: true, ..Default::default() };
    let stored: ShellState = serde_json::from_str(&serde_json::to_string(&shell).unwrap()).unwrap();
    assert!(stored.dirty);
    let old: ShellState = serde_json::from_str("{}").unwrap();
    assert!(!old.dirty, "stores written before have no flag");
}

#[test]
fn the_schematic_crosshair_setting_is_stored_with_the_shell() {
    let shell = ShellState { full_crosshair: true, ..Default::default() };
    let stored: ShellState = serde_json::from_str(&serde_json::to_string(&shell).unwrap()).unwrap();
    assert!(stored.full_crosshair);
    let old: ShellState = serde_json::from_str("{}").unwrap();
    assert!(!old.full_crosshair, "stores written before use the short crosshair");
}

#[test]
fn catalog_logos_are_shown_unless_switched_off() {
    let shell = ShellState { catalog_logos: false, ..Default::default() };
    let stored: ShellState = serde_json::from_str(&serde_json::to_string(&shell).unwrap()).unwrap();
    assert!(!stored.catalog_logos);
    let old: ShellState = serde_json::from_str("{}").unwrap();
    assert!(old.catalog_logos, "stores written before show the logos");
}

#[test]
fn the_discord_button_is_shown_until_hidden() {
    let shell = ShellState { discord_button: false, ..Default::default() };
    let stored: ShellState = serde_json::from_str(&serde_json::to_string(&shell).unwrap()).unwrap();
    assert!(!stored.discord_button);
    let old: ShellState = serde_json::from_str("{}").unwrap();
    assert!(old.discord_button, "stores written before show the button");
}

#[test]
fn wheel_source_policy_is_stored_with_the_shell() {
    let shell = ShellState {
        nav: openecraft_ui::nav::Settings {
            wheel_source_policy: openecraft_ui::nav::WheelSourcePolicy::AssumeWindowsTrackpad,
            ..Default::default()
        },
        ..Default::default()
    };
    let stored = serde_json::to_value(&shell).unwrap();
    let restored: ShellState = serde_json::from_value(stored.clone()).unwrap();
    assert_eq!(
        restored.nav.wheel_source_policy,
        openecraft_ui::nav::WheelSourcePolicy::AssumeWindowsTrackpad
    );

    let mut old_value = serde_json::to_value(ShellState {
        nav: openecraft_ui::nav::Settings {
            wheel_source_policy: openecraft_ui::nav::WheelSourcePolicy::Strict,
            ..Default::default()
        },
        ..Default::default()
    })
    .unwrap();
    old_value
        .as_object_mut()
        .unwrap()
        .remove("wheel_source_policy_migrated");
    let mut old: ShellState = serde_json::from_value(old_value).unwrap();
    old.migrate_wheel_source_policy();
    assert_eq!(
        old.nav.wheel_source_policy,
        openecraft_ui::nav::WheelSourcePolicy::AssumeWindowsTrackpad,
        "previously saved default settings pan on unknown-source input"
    );

    let mut customized = ShellState {
        wheel_source_policy_migrated: true,
        nav: openecraft_ui::nav::Settings {
            wheel_source_policy: openecraft_ui::nav::WheelSourcePolicy::Strict,
            ..Default::default()
        },
        ..Default::default()
    };
    customized.migrate_wheel_source_policy();
    assert_eq!(
        customized.nav.wheel_source_policy,
        openecraft_ui::nav::WheelSourcePolicy::Strict,
        "an explicit user choice is preserved"
    );
}

#[test]
fn the_startup_setting_is_stored_with_the_shell() {
    use crate::startup::{ServerProject, Startup, Target};
    let startup = Startup::Project(Target::Server(ServerProject { url: "http://srv:8091".into(), name: "plant".into() }));
    let shell = ShellState { startup: startup.clone(), ..Default::default() };
    let stored: ShellState = serde_json::from_str(&serde_json::to_string(&shell).unwrap()).unwrap();
    assert_eq!(stored.startup, startup);
    let old: ShellState = serde_json::from_str("{}").unwrap();
    assert_eq!(old.startup, Startup::ProjectManager, "the editor starts on File › Start");
}

#[test]
fn the_former_default_of_reopening_the_last_project_becomes_the_start_page() {
    use crate::startup::Startup;
    // Stored by an earlier version, which reopened the last project by default.
    let mut old: ShellState = serde_json::from_str(r#"{"startup":"ReopenLast"}"#).unwrap();
    old.migrate_startup();
    assert_eq!(old.startup, Startup::ProjectManager);
    // Chosen again in Settings › On startup: it stays.
    let mut chosen: ShellState = serde_json::from_str(&serde_json::to_string(&old).unwrap()).unwrap();
    chosen.startup = Startup::ReopenLast;
    chosen.migrate_startup();
    assert_eq!(chosen.startup, Startup::ReopenLast);
    let mut other: ShellState = serde_json::from_str(r#"{"startup":"ProjectServer"}"#).unwrap();
    other.migrate_startup();
    assert_eq!(other.startup, Startup::ProjectServer);
}

#[test]
fn counts_of_one_use_their_own_sentence() {
    openecraft_i18n::with_lang(openecraft_i18n::Lang::En, || {
        assert_eq!(errors_warnings(1, 1), "1 error, 1 warning");
        assert_eq!(errors_warnings(1, 3), "1 error, 3 warnings");
        assert_eq!(errors_warnings(2, 1), "2 errors, 1 warning");
        assert_eq!(errors_warnings(0, 0), "0 errors, 0 warnings");
        assert_eq!(counted(1, "1 note", "x".into()), "1 note");
        assert_eq!(counted(4, "1 note", "4 notes".into()), "4 notes");
    });
}

#[test]
fn updates_switched_off_before_stay_off() {
    let mut old: ShellState = serde_json::from_str(r#"{"update_check":false}"#).unwrap();
    old.migrate_update_check();
    assert_eq!(old.updates, crate::updater::Policy::Off);
    let mut new: ShellState = serde_json::from_str("{}").unwrap();
    new.migrate_update_check();
    assert_eq!(new.updates, crate::updater::Policy::Automatic, "stores written before install as before");
    let shell = ShellState { updates: crate::updater::Policy::Ask, skipped_version: "0.2.0".into(), ..Default::default() };
    let stored: ShellState = serde_json::from_str(&serde_json::to_string(&shell).unwrap()).unwrap();
    assert_eq!(stored.updates, crate::updater::Policy::Ask);
    assert_eq!(stored.skipped_version, "0.2.0");
}

#[test]
fn a_new_desktop_project_is_saved_as_a_project_folder() {
    assert_eq!(files::save_ext(None, true), "oecproj");
    assert_eq!(files::save_ext(Some("plant.oecproj"), true), "oecproj");
    assert_eq!(files::save_ext(Some("plant.oec"), true), "oec", "a file stays a file");
    assert_eq!(files::save_ext(None, false), "oec", "the web editor downloads one file");
}

/// The editor with the demo project open.
fn demo_app() -> (App, egui::Context) {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.session = crate::session::Session::new(openecraft_core::sample::demo_project(), None);
    app.closed = false;
    (app, ctx)
}

#[test]
fn a_folder_that_fails_to_open_at_the_start_is_detached() {
    let dir = std::env::temp_dir().join(format!("openecraft-app-{}-reopen", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let prj = openecraft_core::sample::demo_project();
    openecraft_core::store::layout::ProjectFolder::create(&dir.join("plant"), &prj).unwrap();
    let manifest = std::fs::read_dir(dir.join("plant")).unwrap().flatten().map(|e| e.path()).find(|p| openecraft_core::store::layout::is_manifest(p)).unwrap();
    let page = std::fs::read_dir(dir.join("plant/pages")).unwrap().flatten().map(|e| e.path()).next().unwrap();
    let good = std::fs::read_to_string(&page).unwrap();
    std::fs::write(&page, format!("<<<<<<< HEAD\n{good}\n=======\n{good}\n>>>>>>> theirs\n")).unwrap();
    for unsaved in [false, true] {
        let (mut app, ctx) = demo_app();
        app.session.file_name = Some(manifest.display().to_string());
        app.reopen_folder(&ctx, manifest.display().to_string(), unsaved);
        assert_eq!(app.session.file_name, None, "Save asks for a new place");
        assert!(app.messages.last().is_some_and(|m| m.level == crate::style::Level::Error));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The storage of eframe in memory.
#[derive(Default)]
struct Memory(HashMap<String, String>);

impl eframe::Storage for Memory {
    fn get_string(&self, key: &str) -> Option<String> {
        self.0.get(key).cloned()
    }

    fn set_string(&mut self, key: &str, value: String) {
        self.0.insert(key.to_string(), value);
    }

    fn remove_string(&mut self, key: &str) {
        self.0.remove(key);
    }

    fn flush(&mut self) {}
}

#[test]
fn a_stored_project_that_cannot_be_read_leaves_the_demo_without_the_file() {
    // As a copy of a newer format: `archive::unpack` refuses it (tested in core).
    let mut storage = Memory::default();
    storage.set_string("project_packed", "oec-deflate-base64:not a project".into());
    storage.set_string("file_name", serde_json::to_string(&Some("plant.oec")).unwrap());
    let mut cc = eframe::CreationContext::_new_kittest(egui::Context::default());
    cc.storage = Some(&storage);
    let app = App::new(&cc);
    // Saving the demo must not replace the file the copy belonged to.
    assert_eq!(app.session.file_name, None);
    // The user learns why the copy is not shown.
    assert!(app.messages.iter().any(|m| m.text.starts_with("The recovery copy of the last session") && m.level == crate::style::Level::Error));
    assert_eq!(app.session.prj.info.name, openecraft_core::sample::demo_project().info.name);
    // A readable copy is shown and keeps its file.
    let mut prj = Project::default();
    prj.info.name = "Stored".into();
    storage.set_string("project_packed", openecraft_core::archive::pack(&prj));
    let mut cc = eframe::CreationContext::_new_kittest(egui::Context::default());
    cc.storage = Some(&storage);
    let app = App::new(&cc);
    assert_eq!((app.session.prj.info.name.as_str(), app.session.file_name.as_deref()), ("Stored", Some("plant.oec")));
}

#[test]
fn a_stored_copy_that_cannot_be_read_and_its_file_are_kept_until_the_project_changes() {
    let mut app = App::new(&eframe::CreationContext::_new_kittest(egui::Context::default()));
    let dir = std::env::temp_dir().join(format!("openecraft-app-foreign-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    app.autosave.use_store_for_test(openecraft_ui::io::Store::at(dir.display().to_string()));
    app.autosave.foreign_copy = true;
    app.session = crate::session::Session::new(openecraft_core::sample::demo_project(), None);
    let mut storage = Memory::default();
    let (packed, file_name) = ("oec-deflate-base64:a copy of a newer version".to_string(), serde_json::to_string(&Some("plant.oec")).unwrap());
    storage.set_string("project_packed", packed.clone());
    storage.set_string("file_name", file_name.clone());
    eframe::App::save(&mut app, &mut storage);
    assert_eq!((storage.get_string("project_packed"), storage.get_string("file_name")), (Some(packed.clone()), Some(file_name.clone())));
    // An edit makes the project the user's.
    app.session.prj.legacy_mut().info.name = "edited".into();
    app.session.commit(true);
    eframe::App::save(&mut app, &mut storage);
    assert_ne!(storage.get_string("project_packed"), Some(packed));
    assert_eq!(storage.get_string("file_name"), Some("null".into()));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_split_project_of_a_newer_format_is_not_reopened_at_start() {
    use openecraft_core::model::NEWEST_FORMAT;
    let dir = std::env::temp_dir().join(format!("openecraft-app-newer-split-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let index = dir.join("plant.oecp");
    openecraft_core::store::FolderStore::create(&index, &Project::default()).unwrap();
    let mut file: serde_json::Value = serde_json::from_slice(&std::fs::read(&index).unwrap()).unwrap();
    file["project"]["format"] = (NEWEST_FORMAT + 1).into();
    std::fs::write(&index, serde_json::to_vec(&file).unwrap()).unwrap();
    let mut storage = Memory::default();
    storage.set_string("project_packed", openecraft_core::archive::pack(&Project::default()));
    storage.set_string("file_name", serde_json::to_string(&Some(index.display().to_string())).unwrap());
    let mut cc = eframe::CreationContext::_new_kittest(egui::Context::default());
    cc.storage = Some(&storage);
    let app = App::new(&cc);
    // The copy of the last session is not attached to the folder, and the refusal is told.
    assert_eq!(app.session.file_name, None);
    assert!(app.messages.iter().any(|m| m.level == crate::style::Level::Error && m.detail.contains("newer version")), "{:?}", app.messages.iter().map(|m| &m.detail).collect::<Vec<_>>());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_stored_copy_that_cannot_be_read_and_its_file_stay_after_the_start_up() {
    let mut storage = Memory::default();
    let (packed, file_name) = ("oec-deflate-base64:a copy of a newer version".to_string(), serde_json::to_string(&Some("plant.oec")).unwrap());
    storage.set_string("project_packed", packed.clone());
    storage.set_string("file_name", file_name.clone());
    let mut cc = eframe::CreationContext::_new_kittest(egui::Context::default());
    cc.storage = Some(&storage);
    // The default start-up (File › Start) closes the project: no change of the user.
    let mut app = App::new(&cc).start(false, false, None);
    eframe::App::save(&mut app, &mut storage);
    assert_eq!((storage.get_string("project_packed"), storage.get_string("file_name")), (Some(packed), Some(file_name)));
}

#[test]
fn a_folder_of_an_older_format_reopened_at_the_start_asks_first() {
    let dir = std::env::temp_dir().join(format!("openecraft-app-{}-older-folder", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    openecraft_core::store::layout::ProjectFolder::create(&dir.join("plant"), &openecraft_core::sample::demo_project()).unwrap();
    let manifest = std::fs::read_dir(dir.join("plant")).unwrap().flatten().map(|e| e.path()).find(|p| openecraft_core::store::layout::is_manifest(p)).unwrap().display().to_string();
    let index = dir.join("plant/project.json");
    let mut json: serde_json::Value = serde_json::from_slice(&std::fs::read(&index).unwrap()).unwrap();
    json["project"]["format"] = 2.into();
    let old = serde_json::to_string_pretty(&json).unwrap();
    std::fs::write(&index, &old).unwrap();
    let backup = dir.join("plant.format2.bak");
    // A folder of the current format is read again without a question or a message.
    let current = dir.join("current");
    openecraft_core::store::layout::ProjectFolder::create(&current, &openecraft_core::sample::demo_project()).unwrap();
    let current = std::fs::read_dir(&current).unwrap().flatten().map(|e| e.path()).find(|p| openecraft_core::store::layout::is_manifest(p)).unwrap().display().to_string();
    let (mut app, ctx) = demo_app();
    app.session.file_name = Some(current.clone());
    app.reopen_folder(&ctx, current.clone(), false);
    assert!(app.upgrade.pending().is_none() && app.messages.is_empty(), "{:?}", app.messages.iter().map(|m| &m.text).collect::<Vec<_>>());
    assert_eq!(app.session.file_name.as_deref(), Some(current.as_str()));
    for unsaved in [false, true] {
        // Cancel: the recovered project stays, unsaved and detached from the folder.
        let (mut app, ctx) = demo_app();
        app.session.file_name = Some(manifest.clone());
        app.reopen_folder(&ctx, manifest.clone(), unsaved);
        let up = app.upgrade.discard().expect("the question waits");
        (up.decline)(&mut app);
        assert_eq!(app.session.file_name, None, "Save asks for a new place");
        assert!(app.session.dirty());
        assert_eq!(std::fs::read_to_string(&index).unwrap(), old);
        assert!(!backup.exists());
        // Upgrade: the folder is kept beside it first.
        app.session.file_name = Some(manifest.clone());
        app.reopen_folder(&ctx, manifest.clone(), unsaved);
        let up = app.upgrade.discard().unwrap();
        app.agree_upgrade(&ctx, up);
        assert_eq!(app.session.file_name.as_deref(), Some(manifest.as_str()));
        assert!(backup.join("project.json").is_file());
        std::fs::remove_dir_all(&backup).unwrap();
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_recovery_copy_of_an_older_project_file_asks_at_the_start() {
    let dir = std::env::temp_dir().join(format!("openecraft-app-{}-older-file", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("old.oec");
    let old = r#"{ "info": { "name": "Old" }, "pages": [], "next_id": 1 }"#;
    std::fs::write(&file, old).unwrap();
    let backup = dir.join("old.oec.format0.bak");
    let mut storage = Memory::default();
    // The recovery copy itself is of the current format: it is the app's own.
    storage.set_string("project_packed", openecraft_core::archive::pack(&Project::default()));
    storage.set_string("file_name", serde_json::to_string(&Some(file.display().to_string())).unwrap());
    let mut cc = eframe::CreationContext::_new_kittest(egui::Context::default());
    cc.storage = Some(&storage);
    // Cancel: the copy stays, unsaved and detached from the file.
    let mut app = App::new(&cc);
    let up = app.upgrade.discard().expect("the question waits");
    (up.decline)(&mut app);
    assert_eq!(app.session.file_name, None);
    assert!(app.session.dirty());
    assert!(!backup.exists());
    // Upgrade: the original is kept, the copy stays attached to the file.
    let mut app = App::new(&cc);
    let up = app.upgrade.discard().unwrap();
    app.agree_upgrade(&cc.egui_ctx, up);
    assert_eq!(app.session.file_name.as_deref(), Some(file.display().to_string().as_str()));
    assert_eq!(std::fs::read_to_string(&backup).unwrap(), old);
    // A start-up that opens no project of the last session drops the question.
    let app = App::new(&cc).start(false, false, None);
    assert!(app.upgrade.pending().is_none());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), old);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The storage of a start-up whose last session restores `file` (`unsaved`: with changes).
fn restored(file: &std::path::Path, unsaved: bool) -> Memory {
    let mut storage = Memory::default();
    storage.set_string("project_packed", openecraft_core::archive::pack(&Project::default()));
    storage.set_string("file_name", serde_json::to_string(&Some(file.display().to_string())).unwrap());
    storage.set_string(UI_KEY, serde_json::to_string(&ShellState { dirty: unsaved, ..Default::default() }).unwrap());
    storage
}

#[test]
fn a_file_given_at_the_start_drops_the_question_about_the_restored_one() {
    let dir = std::env::temp_dir().join(format!("openecraft-app-{}-start-file", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let old = dir.join("old.oec");
    std::fs::write(&old, r#"{ "info": { "name": "Old" }, "pages": [], "next_id": 1 }"#).unwrap();
    let other = dir.join("plant.oec");
    std::fs::write(&other, openecraft_core::sample::demo_project().to_json()).unwrap();
    let storage = restored(&old, false);
    let mut cc = eframe::CreationContext::_new_kittest(egui::Context::default());
    cc.storage = Some(&storage);
    let app = App::new(&cc);
    assert!(app.upgrade.pending().is_some());
    // The question is about a project the user does not open: dropped, not answered.
    let app = app.start(false, false, Some(other.display().to_string()));
    assert!(app.upgrade.pending().is_none());
    assert_eq!(app.session.file_name.as_deref(), Some(old.display().to_string().as_str()), "not detached");
    assert!(!dir.join("old.oec.format0.bak").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_restored_split_project_of_an_older_format_with_changes_asks_at_the_start() {
    let dir = std::env::temp_dir().join(format!("openecraft-app-{}-older-split", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let index = dir.join("plant").join("plant.oecp");
    openecraft_core::store::FolderStore::create(&index, &Project::default()).unwrap();
    let mut file: serde_json::Value = serde_json::from_slice(&std::fs::read(&index).unwrap()).unwrap();
    file["project"]["format"] = 2.into();
    std::fs::write(&index, serde_json::to_vec(&file).unwrap()).unwrap();
    for unsaved in [false, true] {
        let storage = restored(&index, unsaved);
        let mut cc = eframe::CreationContext::_new_kittest(egui::Context::default());
        cc.storage = Some(&storage);
        let mut app = App::new(&cc);
        let up = app.upgrade.discard().unwrap_or_else(|| panic!("the question waits (unsaved: {unsaved})"));
        assert!(up.question.contains("plant.format2.bak"), "{}", up.question);
        (up.decline)(&mut app);
        assert_eq!(app.session.file_name, None);
        assert!(app.session.dirty());
    }
    assert!(!dir.join("plant.format2.bak").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_restored_file_that_cannot_be_read_is_detached_at_the_start() {
    // A folder in place of the file: it is there but cannot be read as a file.
    let dir = std::env::temp_dir().join(format!("openecraft-app-{}-unreadable", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let file = dir.join("old.oec");
    std::fs::create_dir_all(&file).unwrap();
    let storage = restored(&file, false);
    let mut cc = eframe::CreationContext::_new_kittest(egui::Context::default());
    cc.storage = Some(&storage);
    let app = App::new(&cc);
    assert!(app.upgrade.pending().is_none());
    assert_eq!(app.session.file_name, None, "Save asks for a new place");
    assert!(app.messages.iter().any(|m| m.level == crate::style::Level::Error));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_project_file_that_cannot_be_read_is_told() {
    let (mut app, ctx) = demo_app();
    let missing = std::env::temp_dir().join(format!("openecraft-app-{}-missing.oec", std::process::id()));
    app.request_replace(&ctx, Replace::Path(missing.display().to_string()));
    assert!(app.messages.last().is_some_and(|m| m.level == crate::style::Level::Error));
}
