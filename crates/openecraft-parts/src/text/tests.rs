use super::*;

#[test]
fn natural_order() {
    let mut v = vec!["-K10", "-K2", "-F1", "-K1"];
    v.sort_by(|a, b| natural_cmp(a, b));
    assert_eq!(v, vec!["-F1", "-K1", "-K2", "-K10"]);
}

/// [`natural_cmp`] as it was before issue #2342: it copied every part of both texts.
fn natural_cmp_before(a: &str, b: &str) -> std::cmp::Ordering {
    fn chunks(s: &str) -> Vec<(bool, String)> {
        let mut out: Vec<(bool, String)> = Vec::new();
        for c in s.chars() {
            let d = c.is_ascii_digit();
            match out.last_mut() {
                Some((ld, buf)) if *ld == d => buf.push(c),
                _ => out.push((d, c.to_string())),
            }
        }
        out
    }
    let (ca, cb) = (chunks(a), chunks(b));
    for (x, y) in ca.iter().zip(cb.iter()) {
        let ord = if x.0 && y.0 {
            let nx: u64 = x.1.parse().unwrap_or(0);
            let ny: u64 = y.1.parse().unwrap_or(0);
            nx.cmp(&ny).then_with(|| x.1.cmp(&y.1))
        } else {
            x.1.cmp(&y.1)
        };
        if ord != std::cmp::Ordering::Equal {
            return ord;
        }
    }
    ca.len().cmp(&cb.len())
}

#[test]
fn the_natural_order_is_the_one_before() {
    let texts = [
        "", " ", "-", "0", "00", "1", "01", "001", "10", "2", "a", "A", "a1", "a01", "a1b", "a1b2", "a1b02", "a1b10", "a2", "1a", "1a1", "01a", "a-1", "a.1",
        "=C1-K1", "=C1-K10", "=C1-K2", "=C10-K1", "=C2-K1", "=C1+S1-X1:1", "=C1+S1-X1:PE", "-X1:1.2", "-X1:1.10",
        // Beyond u64 a number counts as 0, before its text.
        "18446744073709551615", "18446744073709551616", "99999999999999999999999", "a18446744073709551616b", "a0b",
        // More than one byte; digits of other scripts are no digits here.
        "ä", "ä1", "ä10", "ä2", "Ω3", "1Ω", "1Ω2", "²", "a²1", "٣", "٣1", "1٣", "日本1", "日本10", "日本2", "😀2", "😀10",
    ];
    for a in texts {
        for b in texts {
            assert_eq!(natural_cmp(a, b), natural_cmp_before(a, b), "{a:?} {b:?}");
        }
    }
}

#[test]
fn dates() {
    assert_eq!(date_from_unix(0), "1970-01-01");
    assert_eq!(date_from_unix(951_782_400), "2000-02-29");
    assert_eq!(date_from_unix(1_792_713_600), "2026-10-23");
    assert_eq!(date_time_from_unix(1_792_713_600 + 3723), "2026-10-23 01:02");
    assert_eq!(unix_from_date("1970-01-01"), Some(0));
    assert_eq!(unix_from_date("2000-02-29"), Some(951_782_400));
    assert_eq!(unix_from_date("2026-10-23T01:02:03+02:00"), Some(1_792_713_600 + 3723));
    assert_eq!(unix_from_date("2026-10-23 01:02:03"), Some(1_792_713_600 + 3723));
    assert_eq!(unix_from_date("23.10.2026"), None);
    assert_eq!(unix_from_date("2026-13-01"), None);
    assert_eq!(unix_from_date(""), None);
}

#[test]
fn wildcards() {
    let yes = [("", ""), ("*", ""), ("*", "abc"), ("a*", "abc"), ("*c", "abc"), ("a?c", "abc"), ("*b*", "abc"), ("a*b*c", "aXbYc"), ("**", "x"), ("a*a", "aa"), ("*ab", "aab")];
    for (p, t) in yes {
        assert!(wildcard(p, t), "{p} matches {t}");
    }
    let no = [("", "a"), ("?", ""), ("a", "A"), ("a*", "ba"), ("*b", "bc"), ("a*a", "a"), ("a?", "a"), ("*x*", "abc")];
    for (p, t) in no {
        assert!(!wildcard(p, t), "{p} does not match {t}");
    }
}

#[test]
fn wildcards_of_long_texts_are_cheap() {
    // The recursive match before overflowed the stack and took exponential time here.
    let long = "x".repeat(1_000_000);
    assert!(wildcard("*", &long));
    assert!(!wildcard("*y", &long));
    let a = "a".repeat(5_000);
    assert!(!wildcard("*a*a*a*a*a*a*a*a*a*b", &a));
}
