use super::*;
use crate::model::{Loss, LossKind};

#[test]
fn each_loss_is_told_once() {
    let loss = |text: &str, count, place: &str| Loss { kind: LossKind::Missing, text: text.into(), count, place: place.into() };
    let losses = (1..8).map(|i| loss("wire", 1, &format!("p{i}"))).chain([loss("text", 3, "")]).collect();
    let src = Source { format: "test".into(), losses, ..Default::default() };
    assert_eq!(imported(&src).unwrap().1, ["wire: 7 (p1, p2, p3, p4, p5, …)", "text: 3"]);
}

#[test]
fn a_loss_is_told_in_the_language_of_the_program() {
    for (_, text) in NOT_KEPT {
        assert!(translation(text, Lang::De).is_some(), "{text} has no translation (crates/openecraft-i18n/src/catalog/core/required.tsv)");
    }
    assert_eq!(translated("terminal without a number", Lang::De), "Klemme ohne Nummer");
    assert_eq!(translated("not in the PLC program: SCALE", Lang::De), "nicht im SPS-Programm: SCALE");
    assert_eq!(translated("no such text: a", Lang::De), "no such text: a");
    assert_eq!(translated("terminal without a number", Lang::En), "terminal without a number");
}
