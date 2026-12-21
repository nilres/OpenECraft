use super::*;

fn with(aspect: Aspect, prefix: Option<&str>, separator: Option<&str>) -> Notation {
    let mut n = Notation::default();
    n.set(aspect, prefix, separator);
    n
}

#[test]
fn the_default_notation_is_eplans_and_passes() {
    let n = Notation::default();
    assert!(n.is_empty());
    assert_eq!(n.prefix(Aspect::Assignment), "==");
    assert_eq!(n.separator(Aspect::Product), ".");
    assert_eq!(check(&n), Ok(()));
}

#[test]
fn iec_81346_levels_with_the_aspects_own_prefix_pass() {
    // `=A1=B2`: a second function aspect is not allowed, so `=` is the next level; `==` is the longest match.
    let n = with(Aspect::Function, None, Some("="));
    assert_eq!(check(&n), Ok(()));
    assert_eq!(check(&with(Aspect::Location, None, Some("+"))), Ok(()));
}

#[test]
fn setting_the_default_removes_the_row() {
    let mut n = with(Aspect::Location, Some("@"), None);
    assert_eq!(n.prefix(Aspect::Location), "@");
    n.set(Aspect::Location, Some("+"), None);
    assert!(n.is_empty());
    n.set(Aspect::Location, None, Some(","));
    assert_eq!((n.prefix(Aspect::Location), n.separator(Aspect::Location)), ("+", ","));
    n.set(Aspect::Location, None, Some(""));
    assert!(n.is_empty());
}

#[test]
fn each_broken_rule_is_refused() {
    let refused = |n: Notation, part: &str| {
        let e = check(&n).unwrap_err();
        assert!(e.contains(part), "{e}");
    };
    refused(with(Aspect::Function, Some("====="), None), "1 to 4");
    refused(with(Aspect::Function, None, Some("...")), "1 or 2");
    refused(with(Aspect::Function, Some("F"), None), "must not contain");
    refused(with(Aspect::Function, Some("1"), None), "must not contain");
    refused(with(Aspect::Function, Some("= "), None), "must not contain");
    refused(with(Aspect::Function, Some("?"), None), "must not contain");
    refused(with(Aspect::Function, None, Some("&")), "must not contain");
    refused(with(Aspect::Location, None, Some("\\")), "must not contain");
    refused(with(Aspect::Function, None, Some("x")), "must not contain");
    // Two aspects with one prefix.
    refused(with(Aspect::Location, Some("="), None), "=A1 would read as either");
    // `=A1+B2` would be a level of the function or a location.
    refused(with(Aspect::Function, None, Some("+")), "=A1+B2");
    // A prefix that is another aspect's separator, the other way round.
    let mut n = with(Aspect::Product, None, Some("~"));
    n.set(Aspect::Other, Some("~"), None);
    refused(n, "-A1~B2");
}

#[test]
fn several_aspects_may_share_a_separator() {
    let mut n = with(Aspect::Function, None, Some(","));
    n.set(Aspect::Location, None, Some(","));
    assert_eq!(check(&n), Ok(()));
}

#[test]
fn the_notation_is_kept_in_the_file_by_aspect_id_and_absent_by_default() {
    use crate::model::structure::Structures;
    assert!(!serde_json::to_string(&Structures::default()).unwrap().contains("notation"));
    let mut s = Structures::default();
    s.notation.set(Aspect::Function, None, Some("="));
    s.notation.set(Aspect::Location, Some("@"), None);
    let text = serde_json::to_string(&s).unwrap();
    assert!(text.contains(r#""notation":[{"aspect":2,"separator":"="},{"aspect":4,"prefix":"@"}]"#), "{text}");
    assert_eq!(serde_json::from_str::<Structures>(&text).unwrap(), s);
    assert!(s.uses_newer_data());
    // A template takes a notation that passes the rules, not a broken one.
    let mut other = Structures::default();
    other.merge(&s);
    assert_eq!(other.notation, s.notation);
    let mut broken = Structures::default();
    broken.notation.set(Aspect::Function, None, Some("+"));
    let mut other = Structures::default();
    other.merge(&broken);
    assert!(other.notation.is_empty());
}
