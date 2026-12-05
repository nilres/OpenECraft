use super::*;

const A: ClientId = ClientId(1);
const B: ClientId = ClientId(2);

/// A transaction that sets `next_id` from `from` to `to`.
fn set_id(client: ClientId, from: u64, to: u64) -> Txn {
    let (mut a, mut b) = (Project::default(), Project::default());
    a.next_id = from;
    b.next_id = to;
    Txn::new(client, Origin::Editor, "set_id", 10, diff(&a, &b).into_iter().map(Op::Typed).collect())
}

fn engine() -> Engine {
    Engine::new(Project { next_id: 1, ..Project::default() })
}

#[test]
fn apply_then_inverse_restores() {
    let mut e = engine();
    let before = e.project().clone();
    let t = set_id(A, 1, 5);
    e.apply(t.clone()).unwrap();
    assert_eq!(e.project().next_id, 5);
    e.apply(t.inverse()).unwrap();
    assert_eq!(*e.project(), before);
}

#[test]
fn log_carries_client_origin_time_command() {
    let mut e = engine();
    let mut t = set_id(B, 1, 2);
    t.origin = Origin::Cli;
    t.time_ms = 777;
    assert_eq!(e.apply(t).unwrap(), Some(1));
    let entry = &e.log().entries()[0];
    assert_eq!(entry.seq, 1);
    assert_eq!((entry.txn.client, entry.txn.origin, entry.txn.time_ms, entry.txn.command.as_str()), (B, Origin::Cli, 777, "set_id"));
}

#[test]
fn undo_and_redo_are_per_client() {
    let mut e = engine();
    e.apply(set_id(A, 1, 2)).unwrap();
    e.apply(set_id(B, 2, 3)).unwrap();
    assert!(e.can_undo(A) && e.can_undo(B));
    // A's step is stale while B's change sits on the same field: refused, nothing changes.
    assert_eq!(e.undo(A, 20), Err(EngineError::Stale("next_id".into())));
    assert!(e.can_undo(A));
    assert_eq!(e.undo(B, 21).unwrap(), Some(3));
    assert_eq!(e.project().next_id, 2);
    assert!(e.can_redo(B) && !e.can_redo(A));
    assert_eq!(e.undo(A, 22).unwrap(), Some(4));
    assert_eq!(e.project().next_id, 1);
    assert_eq!(e.log().entries()[3].txn.time_ms, 22);
    e.redo(A, 23).unwrap();
    e.redo(B, 24).unwrap();
    assert_eq!(e.project().next_id, 3);
    assert_eq!(e.undo(ClientId(9), 25).unwrap(), None);
    assert_eq!(e.redo(ClientId(9), 25).unwrap(), None);
}

#[test]
fn apply_clears_redo_of_its_client_only() {
    let mut e = engine();
    e.apply(set_id(A, 1, 2)).unwrap();
    e.undo(A, 1).unwrap();
    assert!(e.can_redo(A));
    e.apply(set_id(A, 1, 4)).unwrap();
    assert!(!e.can_redo(A));
}

#[test]
fn empty_apply_is_not_logged_and_keeps_redo() {
    let mut e = engine();
    e.apply(set_id(A, 1, 2)).unwrap();
    e.undo(A, 1).unwrap();
    let n = e.log().len();
    assert_eq!(e.apply(Txn::new(A, Origin::Editor, "noop", 2, vec![])).unwrap(), None);
    assert_eq!(e.log().len(), n);
    assert!(e.can_redo(A));
}

#[test]
fn log_tells_undo_and_redo_from_a_command() {
    let mut e = engine();
    e.apply(set_id(A, 1, 2)).unwrap();
    e.undo(A, 5).unwrap();
    e.redo(A, 6).unwrap();
    let kinds: Vec<Kind> = e.log().entries().iter().map(|x| x.kind).collect();
    assert_eq!(kinds, [Kind::Do, Kind::Undo, Kind::Redo]);
}

#[test]
fn failed_second_op_puts_back_the_first() {
    let mut e = engine();
    let before = e.project().clone();
    let mut a = before.clone();
    a.wire_colors = true;
    a.info.name = "x".into();
    let mut ops = diff(&before, &a);
    // The second op does not match: the first one must be rolled back.
    let TypedOp::SetField { before: b, .. } = &mut ops[1] else { panic!("{ops:?}") };
    *b = std::sync::Arc::new(FieldValue::wire_colors(true));
    let t = Txn::new(A, Origin::Editor, "x", 1, ops.into_iter().map(Op::Typed).collect());
    assert_eq!(e.apply(t), Err(EngineError::Stale("wire_colors".into())));
    assert_eq!(*e.project(), before);
}

#[test]
fn bad_op_leaves_state_unchanged() {
    let mut e = engine();
    let before = e.project().clone();
    let mut t = set_id(A, 1, 2);
    t.ops.push(set_id(A, 99, 100).ops.remove(0)); // second op does not match the project
    assert_eq!(e.apply(t), Err(EngineError::Stale("next_id".into())));
    assert_eq!(*e.project(), before);
    assert!(e.log().is_empty());
    assert!(!e.can_undo(A));
}

#[test]
#[should_panic(expected = "typed but set the pages, devices or parts whole")]
fn a_typed_command_may_not_set_the_pages_whole() {
    let mut e = engine().with_typed(&["pages"]);
    let _ = e.apply(set_pages(A));
}

#[test]
fn a_command_not_marked_typed_may_set_the_pages_whole() {
    let mut e = engine().with_typed(&["other"]);
    assert!(e.apply(set_pages(A)).is_ok());
    assert!(e.apply(set_id(A, 1, 2)).is_ok());
    let mut f = engine().with_typed(&["set_id"]);
    assert!(f.apply(set_id(A, 1, 2)).is_ok(), "a field besides the objects is typed");
}

/// A transaction named `pages` that sets the pages whole (as `diff` does where ids repeat).
fn set_pages(client: ClientId) -> Txn {
    let before = engine().project().clone();
    let mut after = before.clone();
    after.pages.push(after.pages[0].clone());
    let op = TypedOp::SetField { before: std::sync::Arc::new(FieldValue::pages(before.pages)), after: std::sync::Arc::new(FieldValue::pages(after.pages)) };
    Txn::new(client, Origin::Editor, "pages", 10, vec![Op::Typed(op)])
}
