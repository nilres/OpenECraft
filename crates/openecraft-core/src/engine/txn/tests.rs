use super::*;
use crate::engine::op::Patch;
use crate::model::Project;

fn txn() -> Txn {
    let b = Project { next_id: 7, ..Project::default() };
    let mut c = b.clone();
    c.wire_colors = true;
    let ops = vec![
        Op::Rebase(Box::new(Patch::between(&Project::default(), &b).unwrap())),
        Op::Rebase(Box::new(Patch::between(&b, &c).unwrap())),
    ];
    Txn::new(ClientId(3), Origin::Mcp, "set_things", 1234, ops)
}

#[test]
fn txn_serde_round_trip_and_defaults() {
    let t = txn();
    let json = serde_json::to_string(&t).unwrap();
    assert!(json.contains("\"mcp\""));
    assert_eq!(serde_json::from_str::<Txn>(&json).unwrap(), t);
    assert_eq!(serde_json::from_str::<Txn>("{}").unwrap(), Txn::default());
}

#[test]
fn inverse_reverses_order_and_keeps_metadata() {
    let t = txn();
    let inv = t.inverse();
    assert_eq!((inv.client, inv.origin, inv.command.as_str(), inv.time_ms), (t.client, t.origin, "set_things", 1234));
    assert_eq!(inv.ops[0], t.ops[1].inverse());
    assert_eq!(inv.ops[1], t.ops[0].inverse());
    assert_eq!(inv.inverse(), t);
}
