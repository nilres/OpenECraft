use super::*;
use serde_json::json;

#[test]
fn each_rule_merges_a_field_changed_on_both_sides() {
    let merge = |rule: MergeRule, base: Value, ours: Value, theirs: Value| rule.merge(Some(&base), Some(&ours), Some(&theirs));
    assert_eq!(merge(MergeRule::Conflict, json!(1), json!(2), json!(3)), None);
    assert_eq!(merge(MergeRule::Ours, json!(1), json!(2), json!(3)), Some(json!(2)));
    assert_eq!(merge(MergeRule::Max, json!(1), json!(2), json!(3)), Some(json!(3)));
    assert_eq!(merge(MergeRule::Min, json!(1), json!(2), json!(3)), Some(json!(2)));
    assert_eq!(merge(MergeRule::Max, json!("a"), json!("b"), json!("c")), None, "no numbers");
    // Ours took "a" away and added "c", theirs added "d".
    assert_eq!(merge(MergeRule::Union, json!(["a", "b"]), json!(["b", "c"]), json!(["a", "b", "d"])), Some(json!(["b", "c", "d"])));
    assert_eq!(MergeRule::Union.merge(None, Some(&json!(["a"])), None), None, "taken away on one side");
}
