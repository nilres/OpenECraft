use super::*;
// uses of the module
use super::super::App;
use openecraft_core::sample::demo_project;
use serde_json::json;

fn args(v: Value) -> Map<String, Value> {
    v.as_object().unwrap().clone()
}

fn project(session: &Session) -> Project {
    Project::clone(&session.prj)
}

/// Calls the tool `name` of the editor's assistant on `session`; whether it changed the project as the host tells.
fn call(session: &mut Session, plugins: &Plugins, name: &str, a: Value) -> (Result<Value, String>, bool) {
    let page = session.page;
    let mut work = Tools(session);
    let mut host = EditorHost::new(plugins, &mut work, page, Vec::new());
    let result = host.call(name, &args(a));
    (result, host.project.changed)
}

/// The writes, the revision and the undo steps of `session`.
fn marks(session: &Session) -> (u64, u64, u64, usize) {
    (session.prj.writes(), session.prj.legacy_writes(), session.history.rev, session.history.undo_steps())
}

#[test]
fn a_tool_that_reads_writes_nothing() {
    let plugins = Plugins::new(Vec::<String>::new());
    let mut session = Session::new(demo_project(), None);
    let (before, marked) = (project(&session), marks(&session));
    for (name, a) in [("list_pages", json!({})), ("get_page", json!({ "page": "1" })), ("get_selection", json!({})), ("check", json!({})), ("list_reports", json!({}))] {
        let (result, changed) = call(&mut session, &plugins, name, a);
        assert!(result.is_ok(), "{name}: {result:?}");
        assert!(!changed, "{name}");
    }
    assert_eq!(marks(&session), marked);
    assert_eq!(project(&session), before);
}

/// Calls a tool that changes the project: one undo step named after it that undo and redo take back and bring again.
fn one_named_step(session: &mut Session, plugins: &Plugins, name: &str, a: Value) {
    let before = project(session);
    let (rev, steps) = (session.history.rev, session.history.undo_steps());
    let (result, changed) = call(session, plugins, name, a);
    assert!(result.is_ok() && changed, "{name}: {result:?}");
    let after = project(session);
    assert_ne!(after, before, "{name} changed the project");
    assert_eq!((session.history.rev, session.history.undo_steps()), (rev + 1, steps + 1), "{name} is one undo step");
    let txn = &session.history.log().entries().last().unwrap().txn;
    assert_eq!((txn.command.as_str(), txn.origin), (name, openecraft_core::engine::Origin::Mcp), "made by an agent");
    assert!(!session.commit(true), "nothing is left to compare");
    session.undo();
    assert_eq!(project(session), before);
    session.redo();
    assert_eq!(project(session), after);
}

#[test]
fn a_tool_that_changes_the_project_is_one_named_undo_step() {
    let plugins = Plugins::new(Vec::<String>::new());
    let mut session = Session::new(demo_project(), None);
    // A command of the plugins and a tool of the host that is none.
    one_named_step(&mut session, &plugins, "set_page", json!({ "page": "1", "description": "Changed by the assistant" }));
    one_named_step(&mut session, &plugins, "add_page", json!({ "description": "Added by the assistant" }));
    assert_eq!(session.prj.pages.last().unwrap().description, "Added by the assistant");
}

#[test]
fn a_tool_that_fails_changes_nothing() {
    let plugins = Plugins::new(Vec::<String>::new());
    let mut session = Session::new(demo_project(), None);
    let (before, marked) = (project(&session), marks(&session));
    for (name, a) in [
        // A command whose parameters fit but whose page is not there.
        ("set_page", json!({ "page": "no such page", "description": "x" })),
        // A tool that is no command and changes the project (it writes a file, which the editor's host does not).
        ("export", json!({ "format": "dxf", "path": "a.dxf" })),
        ("add_page", json!({ "after": "no such page" })),
        ("no_such_tool", json!({})),
    ] {
        let (result, changed) = call(&mut session, &plugins, name, a);
        assert!(result.is_err(), "{name}: {result:?}");
        assert!(!changed, "{name}");
    }
    assert_eq!(marks(&session), marked);
    assert_eq!(project(&session), before);
}

/// The editor on the demo project with a symbol at a coordinate that is no number.
fn app_with_nan() -> App {
    let mut prj = demo_project();
    let page = prj.pages.iter().position(|p| !p.symbols.is_empty()).unwrap();
    prj.pages[page].symbols[0].pos.x = f32::NAN;
    let mut app = App::new(&eframe::CreationContext::_new_kittest(egui::Context::default()));
    app.session = Session::new(prj, None);
    app.closed = false;
    app
}

#[test]
fn a_change_and_a_restore_on_a_page_with_a_nan_lose_nothing() {
    let mut app = app_with_nan();
    let pages = app.session.prj.pages.len();
    app.assistant.checkpoints.push((0, project(&app.session)));
    app.assistant.agent.messages.push(openecraft_assistant::chat::Message::user("Add a page"));
    let steps = app.session.history.undo_steps();
    let (result, changed) = call(&mut app.session, &app.plugins, "add_page", json!({}));
    match result {
        Ok(_) => assert!(changed && app.session.prj.pages.len() == pages + 1 && app.session.history.undo_steps() == steps + 1),
        Err(_) => assert!(!changed && app.session.prj.pages.len() == pages && app.session.history.undo_steps() == steps),
    }
    app.restore_checkpoint(0);
    if app.assistant.agent.notice.is_none() {
        assert_eq!(app.session.prj.pages.len(), pages);
        assert!(app.assistant.agent.messages.is_empty() && app.assistant.checkpoints.is_empty(), "restored: the chat goes back too");
    } else {
        assert_eq!((app.assistant.agent.messages.len(), app.assistant.checkpoints.len()), (1, 1), "not restored: the chat stays");
    }
}
