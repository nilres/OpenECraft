use super::*;
// uses of the module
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
    assert_eq!(session.history.log().entries().last().unwrap().txn.command, name);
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
