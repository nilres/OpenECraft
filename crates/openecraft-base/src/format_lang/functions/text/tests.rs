use super::*;

#[test]
fn a_wildcard_matches_the_whole_text() {
    for (text, pattern, want) in [
        ("", "", true),
        ("", "*", true),
        ("", "?", false),
        ("abc", "abc", true),
        ("abc", "ab", false),
        ("abc", "abcd", false),
        ("abc", "*c", true),
        ("abc", "a*", true),
        ("abc", "***", true),
        ("abc", "a*b*c", true),
        ("abcbc", "a*bc", true),
        ("ab", "a?b", false),
        ("äb", "?b", true),
        ("a*b", "a?b", true),
    ] {
        assert_eq!(wildcard(text, pattern), want, "{text:?} {pattern:?}");
    }
}

#[test]
fn a_wildcard_with_many_stars_is_not_exponential() {
    let text = "a".repeat(2000);
    let pattern = format!("{}b", "a*".repeat(500));
    assert!(!wildcard(&text, &pattern));
}

#[test]
fn a_number_pattern_has_places_and_text_around_them() {
    let show = |x: f64, pattern: &str| parse_pattern(pattern).and_then(|p| p.render(x));
    assert_eq!(show(1234.5, "#,##0.00").unwrap(), "1,234.50");
    assert_eq!(show(0.0, "#").unwrap(), "0");
    assert_eq!(show(0.0, "0.##").unwrap(), "0");
    assert_eq!(show(1234567.891, "#,##0.###").unwrap(), "1,234,567.891");
    assert_eq!(show(999.999, "#,##0.00").unwrap(), "1,000.00");
    assert_eq!(show(-0.001, "0.00").unwrap(), "0.00");
    assert_eq!(show(5.0, "[00]").unwrap(), "[05]");
    assert_eq!(show(0.5, "0%").unwrap(), "50%");
    assert_eq!(show(2.5, "0").unwrap(), "3");
    assert_eq!(show(-2.5, "0").unwrap(), "-3");
    for bad in ["", "abc", "0.0.0", "0.#0", "0.0000000000000000"] {
        assert!(parse_pattern(bad).is_err(), "{bad}");
    }
}

#[test]
fn a_huge_number_does_not_break_a_pattern() {
    let p = parse_pattern("#,##0.00").unwrap();
    assert!(p.render(1e308).is_ok());
    assert!(p.render(f64::INFINITY).is_err());
}

#[test]
fn a_language_without_a_text_is_empty_not_the_neutral_one() {
    let v = |lang: &str| lang_of("de_DE@Eingang;??_??@Q;", lang);
    assert_eq!(v("de"), Value::Text("Eingang".into()));
    assert_eq!(v("fr"), Value::Empty);
    assert_eq!(v("neutral"), Value::Text("Q".into()));
    assert_eq!(lang_of("de_DE@;en_US@Input;", "de"), Value::Empty);
}

fn lang_of(text: &str, language: &str) -> Value {
    lang(&[Value::Text(text.into()), Value::Text(language.into())]).unwrap()
}

#[test]
fn title_case_follows_unicode() {
    assert_eq!(title("élan vital-ÉCOLE o'neil"), "Élan Vital-École O'Neil");
}

#[test]
fn the_position_of_a_text_counts_characters() {
    let at = |t: &str, n: &str, from: Option<f64>| {
        let mut args = vec![Value::Text(t.into()), Value::Text(n.into())];
        args.extend(from.map(Value::Num));
        index_of(&args).unwrap()
    };
    assert_eq!(at("äöüab", "ab", None), Value::Num(4.0));
    assert_eq!(at("abab", "ab", Some(2.0)), Value::Num(3.0));
    assert_eq!(at("abab", "ab", Some(9.0)), Value::Num(0.0));
    assert_eq!(at("abab", "ab", Some(-3.0)), Value::Num(1.0));
}
