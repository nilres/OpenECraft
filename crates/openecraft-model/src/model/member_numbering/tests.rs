use super::*;

#[test]
fn a_rule_is_kept_by_its_name() {
    let mut prj = Project::default();
    let scheme = |name: &str, start: u32| MemberNumbering { name: name.into(), rule: Numbering { start, letters: Letters::Keep, ..Default::default() } };
    set(&mut prj, scheme("Tens", 10)).unwrap();
    set(&mut prj, scheme("Tens", 100)).unwrap();
    assert_eq!(prj.member_numberings, [scheme("Tens", 100)]);
    assert_eq!(prj.library_member_numbering("Tens"), Some(&scheme("Tens", 100)));
    let bad = Numbering { step: 0, ..Default::default() };
    assert!(set(&mut prj, scheme(" ", 1)).is_err() && set(&mut prj, MemberNumbering { name: "Bad".into(), rule: bad }).is_err());
    assert!(remove(&mut prj, "Other").is_err());
    remove(&mut prj, "Tens").unwrap();
    assert!(prj.member_numberings.is_empty());
}

/// What is written are the keys of the choices, the words the commands take.
#[test]
fn a_rule_is_written_with_the_keys_of_its_choices() {
    let rule = Numbering { sequence: Sequence::Cable, letters: Letters::Keep, levels: Levels::Each, n: Conductor::Skip, pe: Conductor::Count, ..Default::default() };
    let value = serde_json::to_value(&rule).unwrap();
    assert_eq!([&value["sequence"], &value["letters"], &value["levels"], &value["n"], &value["pe"]], [rule.sequence.key(), rule.letters.key(), rule.levels.key(), rule.n.key(), rule.pe.key()]);
    assert_eq!(serde_json::from_value::<Numbering>(value).unwrap(), rule);
    assert_eq!(serde_json::from_str::<Numbering>("{}").unwrap(), Numbering::default());
    // The list is written only where there is one.
    assert!(serde_json::to_value(Numbering::default()).unwrap().get("designations").is_none());
    let listed = Numbering { designations: vec!["U1".into(), "V1".into()], ..Default::default() };
    assert_eq!(serde_json::from_value::<Numbering>(serde_json::to_value(&listed).unwrap()).unwrap(), listed);
}
