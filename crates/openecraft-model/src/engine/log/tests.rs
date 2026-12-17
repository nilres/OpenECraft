use super::*;

#[test]
fn push_numbers_entries_from_one() {
    let mut log = Log::default();
    assert!(log.is_empty());
    assert_eq!(log.push(Kind::Do, Txn::default()), 1);
    assert_eq!(log.push(Kind::Undo, Txn { command: "x".into(), ..Txn::default() }), 2);
    assert_eq!(log.len(), 2);
    assert_eq!(log.entries()[1].seq, 2);
    assert_eq!(log.entries()[1].kind, Kind::Undo);
}

#[test]
fn log_serde_round_trip() {
    let mut log = Log::default();
    log.push(Kind::Redo, Txn { command: "x".into(), time_ms: 5, ..Txn::default() });
    let json = serde_json::to_string(&log).unwrap();
    assert_eq!(serde_json::from_str::<Log>(&json).unwrap(), log);
}

#[test]
fn entry_without_kind_is_a_do() {
    let e: Entry = serde_json::from_str(r#"{"seq":3,"txn":{}}"#).unwrap();
    assert_eq!(e.kind, Kind::Do);
}
