use super::*;
use crate::model::SymbolInst;

fn rules(set: &[(&str, &str)]) -> Rules {
    let mut prj = Project::default();
    for (key, value) in set {
        crate::settings::set(&mut prj, key, value).unwrap();
    }
    Rules::of(&prj)
}

fn parts(rules: &Rules, tag: &str) -> Vec<String> {
    rules.faults(tag).into_iter().map(|f| f.part).collect()
}

const STRICT: &[(&str, &str)] = &[(IDENTIFIERS, "Capitals and digits"), (LETTERS, "Capitals and digits"), (COUNTER, "Digits only")];

#[test]
fn without_rules_every_tag_is_right() {
    let rules = Rules::of(&Project::default());
    assert!(rules.is_empty());
    assert!(parts(&rules, "=a*b+ä-k1x").is_empty());
}

#[test]
fn each_part_of_a_tag_is_named_alone() {
    let r = rules(STRICT);
    for right in ["-K1", "=A1.B2+CAB1-2K15.1", "==PRD++HALL1#S1-U1-K1", "-KM01"] {
        assert!(parts(&r, right).is_empty(), "{right}: {:?}", r.faults(right));
    }
    for (tag, wrong) in [
        ("-k1", &["k"][..]),
        ("=a1+CAB1-K1", &["a1"]),
        ("=A1.b2+CÄB-Kb1a", &["b2", "CÄB", "Kb", "1a"]),
        ("-Q09.2B", &["2B"]),
        ("-U1a-K1", &["1a"]),
    ] {
        assert_eq!(parts(&r, tag), wrong, "{tag}");
    }
    assert!(r.faults("-K_1")[0].reason.contains('_'));
}

#[test]
fn digits_before_the_letters_are_required_or_forbidden() {
    let r = rules(&[(PREFIX_DIGITS, "Required")]);
    assert_eq!((parts(&r, "-K1"), parts(&r, "-2K1")), (vec!["K1".to_string()], vec![]));
    let r = rules(&[(PREFIX_DIGITS, "Forbidden")]);
    assert_eq!((parts(&r, "-K1"), parts(&r, "-2K1")), (vec![], vec!["2".to_string()]));
    let r = rules(&[(LETTERS, "Capitals and digits"), (PREFIX_DIGITS, "Forbidden")]);
    assert_eq!(parts(&r, "-12"), ["12"], "a number alone has no letters");
}

#[test]
fn further_characters_are_allowed_in_every_part() {
    let r = rules(&[STRICT, &[(SPECIAL, "_ Ä")]].concat());
    assert!(parts(&r, "=Ä_1-K_1").is_empty());
    assert_eq!(parts(&r, "-K/1"), ["K/"]);
}

#[test]
fn the_check_names_a_tag_once_at_its_first_symbol() {
    let mut prj = Project::default();
    for (id, tag) in [(1, "-K1"), (2, "-k2"), (3, "-k2")] {
        prj.pages[0].symbols.push(SymbolInst { id, sym: "coil".into(), tag: tag.into(), ..Default::default() });
    }
    assert!(problems(&prj).is_empty());
    crate::settings::set(&mut prj, LETTERS, "Capitals and digits").unwrap();
    let found = problems(&prj);
    assert_eq!((found.len(), found[0].target), (1, Some((0, 2))));
    assert!(found[0].message().starts_with("-k2"));
}

#[test]
fn every_value_of_the_settings_is_a_rule() {
    for key in [IDENTIFIERS, LETTERS, COUNTER] {
        for value in Charset::KEYS {
            assert!(!rules(&[(key, value)]).is_empty(), "{key} {value}");
        }
        assert_eq!(crate::properties::def(&Project::default(), key).unwrap().choices.len(), Charset::KEYS.len());
    }
    assert_eq!(PREFIX_KEYS.map(|v| rules(&[(PREFIX_DIGITS, v)]).prefix), [Some(false), Some(true)]);
}
