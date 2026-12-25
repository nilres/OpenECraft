use super::*;
use crate::engine::object::{Place, PropRef, Value};
use crate::engine::{diff, Engine, Origin};
use crate::history::History;
use crate::model::{Page, PageKind};

const ME: ClientId = ClientId(0);

fn project() -> Project {
    let mut p = Project { next_id: 3, ..Project::default() };
    p.pages = vec![Page::new(1, "1", "", PageKind::Schematic), Page::new(2, "2", "", PageKind::Schematic)].into();
    p
}

/// A step of `h` that changes `prj` by `f`.
fn step(h: &mut History, prj: &mut Project, f: impl Fn(&mut Project)) {
    let mut next = prj.clone();
    f(&mut next);
    let ops = diff(prj, &next).into_iter().map(Op::Typed).collect();
    assert!(h.track_ops(&next, ops, "edit"));
    *prj = next;
}

/// The change `f` of another client, brought by a sync.
fn sync(h: &mut History, prj: &mut Project, f: impl Fn(&mut Project)) {
    let after = |p: &Project| {
        let mut p = p.clone();
        f(&mut p);
        p
    };
    h.rebase_over(prj, &after, &after, Some(&|_| Some((ClientId(7), Who { author: "Bob".into(), time: String::new() }))));
}

fn name(p: &mut Project, id: u64, name: &str) {
    p.pages.iter_mut().filter(|p| p.id == id).for_each(|p| p.name = name.into());
}

#[test]
fn a_property_the_others_changed_keeps_its_step_from_the_undo_and_leaves_the_rest() {
    let mut prj = project();
    let mut h = History::new(&prj);
    step(&mut h, &mut prj, |p| {
        name(p, 1, "a");
        name(p, 2, "b");
    });
    sync(&mut h, &mut prj, |p| name(p, 1, "theirs"));
    let notice = h.undo(&mut prj).expect("refused");
    assert!(notice.contains("Bob changed") && notice.contains("Undo the rest"), "{notice}");
    // A rebase that is no change of others keeps the refusal.
    h.rebase(&mut prj, |p| {
        let mut p = p.clone();
        p.info.id = "x".into();
        p
    });
    assert!(h.can_undo_rest() && h.undo(&mut prj).is_some());
    assert_eq!(h.undo_rest(&mut prj), None);
    assert_eq!((prj.pages[0].name.as_str(), prj.pages[1].name.as_str()), ("theirs", "2"));
    assert!(!h.can_undo());
}

#[test]
fn a_change_beside_the_step_and_the_next_id_of_others_refuse_nothing() {
    let mut prj = project();
    let mut h = History::new(&prj);
    step(&mut h, &mut prj, |p| {
        p.next_id = 4;
        p.pages.push(Page::new(3, "3", "", PageKind::Schematic));
    });
    step(&mut h, &mut prj, |p| name(p, 1, "a"));
    sync(&mut h, &mut prj, |p| {
        p.next_id = p.next_id.max(5);
        p.pages.iter_mut().filter(|p| p.id == 1).for_each(|p| p.description = "theirs".into());
    });
    assert_eq!((h.undo(&mut prj), h.undo(&mut prj)), (None, None));
    assert_eq!((prj.pages.len(), prj.pages[0].name.as_str(), prj.pages[0].description.as_str()), (2, "1", "theirs"));
}

#[test]
fn a_page_the_others_drew_on_since_is_not_taken_away() {
    let mut prj = project();
    let mut h = History::new(&prj);
    step(&mut h, &mut prj, |p| p.pages.push(Page::new(3, "3", "", PageKind::Schematic)));
    sync(&mut h, &mut prj, |p| p.pages.iter_mut().filter(|p| p.id == 3).for_each(|p| p.description = "theirs".into()));
    assert!(h.undo(&mut prj).expect("refused").contains("Bob"));
    assert_eq!(prj.pages.len(), 3);
    assert!(!h.can_undo(), "told once: nothing of the step can be taken back");
}

#[test]
fn a_write_of_others_in_the_session_still_refuses_after_a_rebase() {
    let mut e = Engine::new(project());
    let rename = |e: &Engine, client, page, name: &str| Txn::new(client, Origin::Editor, "rename", 0, vec![Op::Typed(TypedOp::set(e.project(), page, PropRef::PageName, Value::Text(name.into())).unwrap())]);
    e.apply(rename(&e, ME, 2, "b")).unwrap();
    e.apply(rename(&e, ME, 1, "a")).unwrap();
    e.apply(rename(&e, ClientId(7), 1, "theirs")).unwrap();
    e.rebase(ME, Origin::Editor, 0, Project::clone);
    let conflicts = e.undo_conflicts(ME);
    assert_eq!((conflicts.len(), conflicts[0].by), (1, ClientId(7)));
    assert!(e.undo(ME, 0).is_err());
    assert!(e.drop_overwritten(ME, false) && !e.drop_overwritten(ME, false));
    assert!(e.undo(ME, 0).unwrap().is_some());
    assert_eq!((e.project().pages[0].name.as_str(), e.project().pages[1].name.as_str()), ("theirs", "2"));
}

#[test]
fn ops_meet_on_one_property_or_a_whole_object() {
    let set = |object, prop, text: &str| TypedOp::SetProp { object, page: PROJECT, prop, before: Value::Text(String::new()), after: Value::Text(text.into()) };
    let page = |id| TypedOp::Delete { at: Place { parent: PROJECT, index: 0 }, object: Object::Page(Box::new(Page::new(id, "", "", PageKind::Schematic))) };
    let named = set(1, PropRef::PageName, "a");
    assert!(meet(&named, &set(1, PropRef::PageName, "b")) && meet(&named, &page(1)));
    assert!(!meet(&named, &set(1, PropRef::PageDescription, "b")) && !meet(&named, &page(2)));
}
