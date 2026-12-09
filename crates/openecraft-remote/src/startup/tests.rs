use super::*;

fn plant() -> ServerProject {
    ServerProject { url: "http://srv:8091".into(), name: "plant".into() }
}

#[test]
fn reopen_last_reconnects_a_server_project() {
    assert_eq!(plan(&Startup::ReopenLast, None, Some(&plant())), Action::Open(Target::Server(plant())));
    // A local file is restored as it was, with its unsaved changes.
    assert_eq!(plan(&Startup::ReopenLast, Some("a.oec"), None), Action::Keep);
    assert_eq!(plan(&Startup::ReopenLast, None, None), Action::Keep);
}

#[test]
fn modes_without_the_last_project() {
    assert_eq!(plan(&Startup::ProjectManager, Some("a.oec"), None), Action::ShowStart);
    assert_eq!(plan(&Startup::ProjectServer, None, Some(&plant())), Action::ShowServer);
}

#[test]
fn a_specific_project_opens_unless_it_is_restored() {
    let file = Startup::Project(Target::File("a.oec".into()));
    assert_eq!(plan(&file, Some("a.oec"), None), Action::Keep);
    assert_eq!(plan(&file, Some("b.oec"), None), Action::Open(Target::File("a.oec".into())));
    let server = Startup::Project(Target::Server(plant()));
    // The restored copy is never taken for the open server project.
    assert_eq!(plan(&server, None, Some(&plant())), Action::Open(Target::Server(plant())));
}

#[test]
fn the_mode_keeps_its_target() {
    let mut s = Startup::Project(Target::File("a.oec".into()));
    s.set_mode(Mode::Project, Target::File(String::new()));
    assert_eq!(s, Startup::Project(Target::File("a.oec".into())));
    s.set_mode(Mode::ProjectServer, Target::File(String::new()));
    assert_eq!(s, Startup::ProjectServer);
    for (m, _, _) in MODES {
        s.set_mode(m, Target::File(String::new()));
        assert_eq!(s.mode(), m);
    }
}

#[test]
fn the_origin_tells_where_the_project_is_saved() {
    openecraft_i18n::with_lang(openecraft_i18n::Lang::En, || {
        let p = plant();
        assert_eq!(Origin::File("C:\\work\\a.oec").label(), "Local file: a.oec");
        assert_eq!(Origin::File("C:\\work\\a.oec").save_tip(), "Save locally to a.oec");
        let open = Origin::Server { url: &p.url, name: &p.name, link: Link::Online };
        assert_eq!(open.label(), "Project server: http://srv:8091 / Project: plant");
        assert_eq!(open.save_tip(), "Save to project server: plant");
        let lost = Origin::Server { url: &p.url, name: &p.name, link: Link::Offline };
        assert!(lost.label().ends_with("connection lost"));
        // An ended session, a lost sign-in and a refused project read differently.
        let ended = Origin::Server { url: &p.url, name: &p.name, link: Link::Ended };
        assert!(ended.label().ends_with("reconnecting") && ended.save_tip().contains("opened again"));
        let signed_out = Origin::Server { url: &p.url, name: &p.name, link: Link::SignedOut };
        assert!(signed_out.label().ends_with("sign-in required") && signed_out.save_tip().contains("sign in again"));
        let refused = Origin::Server { url: &p.url, name: &p.name, link: Link::Refused };
        assert!(refused.label().ends_with("not available") && refused.save_tip().contains("local copy"));
        // A local copy never reads like the server project.
        let copy = Origin::Recovery(&p);
        assert_eq!(copy.label(), "Local recovery copy of server project: plant");
        assert!(copy.save_tip().starts_with("Save locally"));
        assert!(copy.is_server() && !Origin::New.is_server());
    });
}

#[test]
fn the_setting_is_stored() {
    let s = Startup::Project(Target::Server(plant()));
    let json = serde_json::to_string(&s).unwrap();
    assert_eq!(serde_json::from_str::<Startup>(&json).unwrap(), s);
}

fn user(values: &[(&str, &str)]) -> settings::Levels {
    settings::Levels { user: values.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(), ..Default::default() }
}

fn reopen(user: Option<bool>, machine: Option<bool>) -> Reopen {
    Reopen { user, machine: machine.map(|on| (on, SettingLevel::Company)) }
}

#[test]
fn the_user_value_wins_then_the_users_choice_then_the_company() {
    let file = Startup::Project(Target::File("a.oec".into()));
    // The user's value wins over everything.
    assert_eq!(effective(&file, false, &reopen(Some(true), Some(false))), Startup::ReopenLast);
    assert_eq!(effective(&Startup::ReopenLast, false, &reopen(Some(false), Some(true))), Startup::ProjectManager);
    // A choice the user made in Settings wins over the company.
    assert_eq!(effective(&file, false, &reopen(None, Some(true))), file);
    assert_eq!(effective(&Startup::ReopenLast, false, &reopen(None, Some(false))), Startup::ReopenLast);
    assert_eq!(effective(&Startup::ProjectServer, false, &reopen(None, Some(true))), Startup::ProjectServer);
    // The company decides only while the user never chose.
    assert_eq!(effective(&Startup::ProjectManager, false, &reopen(None, Some(true))), Startup::ReopenLast);
    assert_eq!(reopen(None, Some(true)).deciding(&Startup::ProjectManager, false), Some((true, SettingLevel::Company)));
    assert_eq!(reopen(None, Some(true)).deciding(&file, false), None);
    // Without a value at any level the stored choice of earlier versions counts.
    for stored in [Startup::ReopenLast, Startup::ProjectServer, file.clone(), Startup::ProjectManager] {
        assert_eq!(effective(&stored, false, &Reopen::default()), stored);
    }
}

#[test]
fn a_start_page_the_user_chose_wins_over_the_company() {
    let company = reopen(None, Some(true));
    // Never chosen (the default, no flag): the company reopens.
    assert_eq!(effective(&Startup::ProjectManager, false, &company), Startup::ReopenLast);
    // Chosen in Settings: the start page stays, the company does not decide.
    assert_eq!(effective(&Startup::ProjectManager, true, &company), Startup::ProjectManager);
    assert_eq!(company.deciding(&Startup::ProjectManager, true), None);
    // The user's own value still wins over the choice.
    assert_eq!(effective(&Startup::ProjectManager, true, &reopen(Some(true), None)), Startup::ReopenLast);
}

#[test]
fn settings_write_the_user_level_only_when_the_reopen_choice_changes() {
    let file = Startup::Project(Target::File("a.oec".into()));
    let none = Reopen::default();
    // A click on the choice already made, or between choices that do not reopen: nothing.
    assert_eq!(none.user_value(&Startup::ProjectManager, false, &Startup::ProjectManager), None);
    assert_eq!(none.user_value(&Startup::ProjectManager, false, &Startup::ProjectServer), None);
    assert_eq!(none.user_value(&Startup::ReopenLast, false, &Startup::ReopenLast), None);
    // The stored choice already gives it: nothing to write either.
    assert_eq!(none.user_value(&Startup::ProjectManager, false, &Startup::ReopenLast), None);
    // A user value that would contradict the new choice is removed.
    assert_eq!(reopen(Some(false), None).user_value(&file, false, &Startup::ReopenLast), Some(""));
    // The start page chosen while the company reopens: the choice holds it, nothing to write.
    assert_eq!(reopen(None, Some(true)).user_value(&Startup::ReopenLast, false, &Startup::ProjectManager), None);
    // The company reopens and the user never chose: choosing reopen writes nothing.
    assert_eq!(reopen(None, Some(true)).user_value(&Startup::ProjectManager, false, &Startup::ReopenLast), None);
}

#[test]
fn the_setting_is_read_from_the_levels_of_this_computer() {
    settings::with_levels(settings::Levels::default(), || assert_eq!(Reopen::installed(), Reopen::default()));
    settings::with_levels(user(&[(settings::REOPEN_PROJECT, "true")]), || assert_eq!(Reopen::installed(), reopen(Some(true), None)));
    let mut levels = user(&[(settings::REOPEN_PROJECT, "false")]);
    levels.company.insert(settings::REOPEN_PROJECT.into(), "true".into());
    levels.workstation.insert(settings::REOPEN_PROJECT.into(), "false".into());
    settings::with_levels(levels.clone(), || {
        assert_eq!(Reopen::installed(), Reopen { user: Some(false), machine: Some((false, SettingLevel::Workstation)) });
    });
    levels.user.clear();
    levels.workstation.clear();
    settings::with_levels(levels, || assert_eq!(Reopen::installed(), reopen(None, Some(true))));
}

#[test]
fn the_last_page_is_found_by_its_id() {
    let mut prj = Project::default();
    prj.pages.clear();
    for (id, name) in [(11, "1"), (12, "2"), (13, "3")] {
        prj.pages.push(openecraft_core::model::Page::new(id, name, "", openecraft_core::model::PageKind::Schematic));
    }
    assert_eq!(last_page(&prj, 12), Some(1));
    // None stored, or the page was deleted: the project opens as before.
    assert_eq!(last_page(&prj, 0), None);
    assert_eq!(last_page(&prj, 99), None);
}

/// A file system of the folders `there` (each holding something), `empty` and `mounted`
/// (mount points); every other path is not there, a root included unless named.
fn fs<'a>(there: &'a [&'a str], empty: &'a [&'a str]) -> impl Fn(&Path) -> std::io::Result<Found> + 'a {
    move |p: &Path| {
        let named = |list: &[&str]| list.iter().any(|d| Path::new(d) == p);
        Ok(if named(empty) { Found::Unsure } else if named(there) { Found::Yes } else { Found::No })
    }
}

fn root() -> &'static str {
    if cfg!(windows) { r"C:\" } else { "/" }
}

fn at(parts: &[&str]) -> String {
    parts.iter().fold(std::path::PathBuf::from(root()), |p, s| p.join(s)).display().to_string()
}

#[test]
fn only_a_file_that_is_not_there_in_a_folder_that_is_counts_as_gone() {
    use std::io::{Error, ErrorKind};
    let file = at(&["work", "b.oec"]);
    let work = at(&["work"]);
    // The folder is there, the file is not: gone.
    assert_eq!(gone(Some(&file), fs(&[&work, root()], &[])), Some(file.as_str()));
    assert_eq!(gone(Some(&file), |_| Ok(Found::Yes)), None);
    // The folder is not there either: two levels missing for a plain file, not judged.
    assert_eq!(gone(Some(&file), fs(&[root()], &[])), None);
    // An I/O error (no right to the folder) keeps the project.
    assert_eq!(gone(Some(&file), |p| if p == Path::new(&work) { Err(Error::from(ErrorKind::PermissionDenied)) } else { Ok(Found::No) }), None);
    // A relative path depends on the folder the editor started in: not judged.
    assert_eq!(gone(Some("b.oec"), |_| Ok(Found::No)), None);
    // A new project has no file to miss.
    assert_eq!(gone(None, |_| Ok(Found::No)), None);
}

#[test]
fn a_file_at_the_root_of_a_missing_drive_is_not_taken_for_gone() {
    // One level below the root: the root is all that tells.
    let file = at(&["plant.oec"]);
    assert_eq!(gone(Some(&file), fs(&[], &[])), None, "the root is not there");
    assert_eq!(gone(Some(&file), fs(&[root()], &[])), Some(file.as_str()), "the root is there");
    // A manifest at the root may miss two levels: without the check of the root, the root
    // that is not there would count as its folder and the project as gone.
    let manifest = at(&["Plant.oecproj"]);
    assert_eq!(gone(Some(&manifest), fs(&[], &[])), None, "the root is not there");
    assert_eq!(gone(Some(&manifest), fs(&[root()], &[])), Some(manifest.as_str()), "the root is there");
    if cfg!(windows) {
        // A drive letter no volume has, on the real file system.
        let free = ('D'..='Z').rev().map(|c| format!(r"{c}:\")).find(|d| Path::new(d).try_exists().is_ok_and(|t| !t));
        if let Some(drive) = free {
            let path = format!("{drive}plant.oec");
            let look = |p: &Path| p.try_exists().map(|t| if t { Found::Yes } else { Found::No });
            assert_eq!(gone(Some(&path), look), None, "{path}");
        }
    }
}

#[test]
fn a_file_in_an_empty_folder_or_on_a_mount_point_is_not_taken_for_gone() {
    // `/mnt/nas` stays an empty folder while the share is not mounted.
    let nas = at(&["mnt", "nas"]);
    let file = at(&["mnt", "nas", "plant.oec"]);
    let manifest = at(&["mnt", "nas", "Plant.oecproj", "Plant.oecproj"]);
    let mnt = at(&["mnt"]);
    for path in [&file, &manifest] {
        assert_eq!(gone(Some(path), fs(&[&mnt, root()], &[&nas])), None, "{path}");
        // The same folder holding something (mounted, the file deleted): gone.
        assert_eq!(gone(Some(path), fs(&[&nas, &mnt, root()], &[])), Some(path.as_str()), "{path}");
    }
}

#[test]
fn a_project_folder_that_is_gone_is_told_by_its_manifest() {
    let work = at(&["work"]);
    let manifest = at(&["work", "Plant.oecproj", "Plant.oecproj"]);
    // The folder of the project is not there, the folder it was in is.
    assert_eq!(gone(Some(&manifest), fs(&[&work, root()], &[])), Some(manifest.as_str()));
    // A plain file two folders down is not judged so far up.
    let file = at(&["work", "sub", "b.oec"]);
    assert_eq!(gone(Some(&file), fs(&[&work, root()], &[])), None);
}

#[test]
fn the_pending_page_belongs_to_its_project() {
    let server = |name: &str| Target::Server(ServerProject { url: "http://srv:8091".into(), name: name.into() });
    let mut pending = Some(PendingPage { of: Target::File("a.oec".into()), page: 12 });
    // Another project opens: the page is dropped, not shown there.
    assert_eq!(PendingPage::take_for(&mut pending, &Target::File("b.oec".into())), None);
    assert_eq!(pending, None);
    let mut pending = Some(PendingPage { of: Target::File("a.oec".into()), page: 12 });
    assert_eq!(PendingPage::take_for(&mut pending, &Target::File("a.oec".into())), Some(12));
    // A server project is known by its server and its name.
    let mut pending = Some(PendingPage { of: Target::Server(plant()), page: 7 });
    assert_eq!(PendingPage::take_for(&mut pending, &server("other")), None);
    let mut pending = Some(PendingPage { of: Target::Server(plant()), page: 7 });
    assert_eq!(PendingPage::take_for(&mut pending, &server("plant")), Some(7));
    assert_eq!(PendingPage::take_for(&mut pending, &server("plant")), None, "taken once");
    let mut pending = Some(PendingPage { of: Target::Server(plant()), page: 7 });
    let other_server = Target::Server(ServerProject { url: "http://other:8091".into(), name: "plant".into() });
    assert_eq!(PendingPage::take_for(&mut pending, &other_server), None, "the same name on another server");
}

