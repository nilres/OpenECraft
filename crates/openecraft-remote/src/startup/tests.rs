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
    assert_eq!(effective(&file, &reopen(Some(true), Some(false))), Startup::ReopenLast);
    assert_eq!(effective(&Startup::ReopenLast, &reopen(Some(false), Some(true))), Startup::ProjectManager);
    // A choice the user made in Settings wins over the company.
    assert_eq!(effective(&file, &reopen(None, Some(true))), file);
    assert_eq!(effective(&Startup::ReopenLast, &reopen(None, Some(false))), Startup::ReopenLast);
    assert_eq!(effective(&Startup::ProjectServer, &reopen(None, Some(true))), Startup::ProjectServer);
    // The company decides only while the user never chose.
    assert_eq!(effective(&Startup::ProjectManager, &reopen(None, Some(true))), Startup::ReopenLast);
    assert_eq!(reopen(None, Some(true)).deciding(&Startup::ProjectManager), Some((true, SettingLevel::Company)));
    assert_eq!(reopen(None, Some(true)).deciding(&file), None);
    // Without a value at any level the stored choice of earlier versions counts.
    for stored in [Startup::ReopenLast, Startup::ProjectServer, file.clone(), Startup::ProjectManager] {
        assert_eq!(effective(&stored, &Reopen::default()), stored);
    }
}

#[test]
fn settings_write_the_user_level_only_when_the_reopen_choice_changes() {
    let file = Startup::Project(Target::File("a.oec".into()));
    let none = Reopen::default();
    // A click on the choice already made, or between choices that do not reopen: nothing.
    assert_eq!(none.user_value(&Startup::ProjectManager, &Startup::ProjectManager), None);
    assert_eq!(none.user_value(&Startup::ProjectManager, &Startup::ProjectServer), None);
    assert_eq!(none.user_value(&Startup::ReopenLast, &Startup::ReopenLast), None);
    // The stored choice already gives it: nothing to write either.
    assert_eq!(none.user_value(&Startup::ProjectManager, &Startup::ReopenLast), None);
    // A user value that would contradict the new choice is removed.
    assert_eq!(reopen(Some(false), None).user_value(&file, &Startup::ReopenLast), Some(""));
    // The start page while the company reopens: only a value of the user holds it.
    assert_eq!(reopen(None, Some(true)).user_value(&Startup::ReopenLast, &Startup::ProjectManager), Some("false"));
    // The company reopens and the user never chose: choosing reopen writes nothing.
    assert_eq!(reopen(None, Some(true)).user_value(&Startup::ProjectManager, &Startup::ReopenLast), None);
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
    assert_eq!(last_page(&prj, 12, true), Some(1));
    // Off, none stored, or the page was deleted: the project opens as before.
    assert_eq!(last_page(&prj, 12, false), None);
    assert_eq!(last_page(&prj, 0, true), None);
    assert_eq!(last_page(&prj, 99, true), None);
}

#[test]
fn only_a_file_that_is_definitely_not_there_is_gone() {
    let file = if cfg!(windows) { r"C:\work\b.oec" } else { "/work/b.oec" };
    assert_eq!(gone(Some(file), |_| Some(false)), Some(file));
    assert_eq!(gone(Some(file), |_| Some(true)), None);
    // An I/O error (an offline network drive, a folder without rights) keeps the project.
    assert_eq!(gone(Some(file), |_| None), None);
    // A relative path depends on the folder the editor started in: not judged.
    assert_eq!(gone(Some("b.oec"), |_| Some(false)), None);
    // A new project has no file to miss.
    assert_eq!(gone(None, |_| Some(false)), None);
}
