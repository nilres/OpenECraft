use super::*;
use openecraft_core::model::{Page, PageKind, Project, Wire};

fn project(session: &Session) -> Project {
    Project::clone(&session.prj)
}

/// A project with the class `Safety` and two wires of it.
fn session() -> Session {
    let mut prj = Project::new_default();
    prj.connection_classes.push(ConnectionClass { name: "Safety".into(), color: "RD".into(), ..Default::default() });
    let mut page = Page::new(prj.new_id(), "1", "", PageKind::Schematic);
    for _ in 0..2 {
        page.wires.push(Wire { id: prj.new_id(), class: "Safety".into(), ..Default::default() });
    }
    prj.pages.push(page);
    Session::new(prj, None)
}

/// Runs `step`, checks that it is one undo step that takes the project back exactly, and redoes it.
fn one_step(session: &mut Session, step: Step) {
    let (before, rev) = (project(session), session.history.rev);
    classes_step(session, step).unwrap();
    let after = project(session);
    assert_ne!(after, before);
    assert_eq!(session.history.rev, rev + 1, "one undo step");
    session.undo();
    assert_eq!(project(session), before);
    session.redo();
    assert_eq!(project(session), after);
}

fn classes_of_wires(session: &Session) -> Vec<String> {
    session.prj.pages.iter().flat_map(|pg| &pg.wires).map(|w| w.class.clone()).collect()
}

#[test]
fn a_renamed_class_keeps_its_wires_and_undoes_in_one_step() {
    let mut s = session();
    one_step(&mut s, Step::Rename(0, "Safety".into(), "Safety SIL2".into()));
    assert_eq!(classes_of_wires(&s), ["Safety SIL2", "Safety SIL2"]);
    one_step(&mut s, Step::Add);
    let taken = s.prj.connection_classes[1].name.clone();
    let (before, rev) = (project(&s), s.history.rev);
    assert!(classes_step(&mut s, Step::Rename(1, taken.clone(), "Safety SIL2".into())).unwrap_err().contains("already exists"));
    assert!(classes_step(&mut s, Step::Rename(1, taken, String::new())).is_err());
    assert!(classes_step(&mut s, Step::Remove(1, "Safety".into())).is_err(), "the row holds another class now");
    assert_eq!((project(&s), s.history.rev), (before, rev));
}

#[test]
fn a_removed_class_releases_its_wires_and_undo_gives_them_back() {
    let mut s = session();
    one_step(&mut s, Step::Remove(0, "Safety".into()));
    assert!(s.prj.connection_classes.is_empty());
    assert_eq!(classes_of_wires(&s), ["", ""]);
    s.undo();
    assert_eq!(classes_of_wires(&s), ["Safety", "Safety"]);
}

#[test]
fn a_class_edit_is_one_undo_step_and_keeps_the_names() {
    let mut s = session();
    let before = project(&s);
    let mut after = s.prj.connection_classes.clone();
    after[0].color = "OG".into();
    after[0].name = "typed, not taken".into();
    open_classes(&mut s, after).unwrap();
    s.commit(true);
    assert_eq!(s.prj.connection_classes[0].color, "OG");
    assert_eq!(s.prj.connection_classes[0].name, "Safety");
    s.undo();
    assert_eq!(project(&s), before);
}
