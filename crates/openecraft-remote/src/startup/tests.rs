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

#[test]
fn the_setting_of_the_levels_wins_over_the_stored_choice() {
    let file = Startup::Project(Target::File("a.oec".into()));
    assert_eq!(effective(&Startup::ProjectManager, Some(true)), Startup::ReopenLast);
    assert_eq!(effective(&file, Some(true)), Startup::ReopenLast);
    // Off, a stored reopen shows the start page; other choices stay.
    assert_eq!(effective(&Startup::ReopenLast, Some(false)), Startup::ProjectManager);
    assert_eq!(effective(&file, Some(false)), file);
    // Without a value at any level the stored choice of earlier versions counts.
    assert_eq!(effective(&Startup::ReopenLast, None), Startup::ReopenLast);
    assert_eq!(effective(&Startup::ProjectServer, None), Startup::ProjectServer);
}

#[test]
fn the_setting_is_read_from_the_levels_of_this_computer() {
    settings::with_levels(settings::Levels::default(), || assert_eq!(reopen_setting(), None));
    settings::with_levels(user(&[(settings::REOPEN_PROJECT, "true")]), || assert_eq!(reopen_setting(), Some((true, SettingLevel::User))));
    // The user's value wins over the company's.
    let mut levels = user(&[(settings::REOPEN_PROJECT, "false")]);
    levels.company.insert(settings::REOPEN_PROJECT.into(), "true".into());
    settings::with_levels(levels.clone(), || assert_eq!(reopen_setting(), Some((false, SettingLevel::User))));
    levels.user.clear();
    settings::with_levels(levels, || assert_eq!(reopen_setting(), Some((true, SettingLevel::Company))));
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
fn a_restored_file_that_is_gone_is_told() {
    let there = |f: &str| f == "a.oec";
    assert_eq!(gone(Some("b.oec"), there), Some("b.oec"));
    assert_eq!(gone(Some("a.oec"), there), None);
    // A new project has no file to miss.
    assert_eq!(gone(None, there), None);
}
