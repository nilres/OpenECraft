use super::*;

fn tag(format: &str, letter: &str, page: &str, column: &str, row: &str, n: u64) -> String {
    let filled = TagFormat::parse(format).unwrap().fill(letter, page, column, row);
    match filled.counter {
        Some((digits, after)) => format!("{}{n:0digits$}{after}", filled.head),
        None => filled.head,
    }
}

#[test]
fn old_formats_become_expressions() {
    assert_eq!(upgrade("{letter}{n}").as_deref(), Some("letter & n"));
    assert_eq!(upgrade("{letter}{page}.{column}{row}").as_deref(), Some("letter & page & \".\" & column & row"));
    assert_eq!(upgrade("{letter}{page:2}.{n:3}x").as_deref(), Some("letter & pad_digits(page, 2) & \".\" & pad(n, 3) & \"x\""));
    assert_eq!(upgrade("{page}{column}{letter}").as_deref(), Some("page & column & letter"));
    assert_eq!(upgrade("a\"b\\{letter}").as_deref(), Some("\"a\\\"b\\\\\" & letter"));
    for not_old in ["letter & n", "{letter", "{name}", "{page:0}", "{page:x}", "x}{letter}", "{letter}}", "", "K"] {
        assert_eq!(upgrade(not_old), None, "{not_old}");
    }
}

#[test]
fn an_expression_with_blocks_of_one_name_is_not_taken_for_the_old_syntax() {
    let expr = "if row = \"A\" {letter} else {row}";
    assert_eq!(upgrade(expr), None);
    let f = TagFormat::parse(expr).unwrap();
    assert_eq!((f.fill("K", "1", "1", "A").head, f.fill("K", "1", "1", "B").head), ("K".to_string(), "B".to_string()));
    // An old format that is an expression too, one that cannot give tags, is still converted.
    assert_eq!(upgrade("{letter}/{n}").as_deref(), Some("letter & \"/\" & n"));
}

#[test]
fn converted_formats_give_the_tags_of_the_old_syntax() {
    let places = [("Q", "9", "2", "B"), ("K", "3.a", "12", "A"), ("XF", "A", "1", "C"), ("M", "123", "4", "D")];
    // (old, the tags the old syntax gave at the places above, the counter at 7)
    let cases: [(&str, [&str; 4]); 6] = [
        ("{letter}{n}", ["Q7", "K7", "XF7", "M7"]),
        ("{letter}{page}.{column}{row}", ["Q9.2B", "K3.a.12A", "XFA.1C", "M123.4D"]),
        ("{letter}{page:2}.{column}{row}", ["Q09.2B", "K03.a.12A", "XFA.1C", "M123.4D"]),
        ("{letter}{page}.{n:2}", ["Q9.07", "K3.a.07", "XFA.07", "M123.07"]),
        ("{page:3}{column:2}{letter}", ["00902Q", "003.a12K", "A01XF", "12304M"]),
        ("{letter}{row:2}{n}_x", ["QB7_x", "KA7_x", "XFC7_x", "MD7_x"]),
    ];
    for (old, want) in cases {
        let new = upgrade(old).unwrap();
        for ((letter, page, column, row), want) in places.iter().zip(want) {
            assert_eq!(tag(old, letter, page, column, row, 7), want, "{old}");
            assert_eq!(tag(&new, letter, page, column, row, 7), want, "{new}");
        }
    }
}

#[test]
fn the_counter_splits_the_tag() {
    let f = TagFormat::parse("letter & page & \".\" & pad(n, 2) & row").unwrap();
    assert_eq!(f.fill("K", "3", "4", "B"), Filled { head: "K3.".into(), counter: Some((2, "B".into())) });
    assert_eq!(TagFormat::parse("letter & page").unwrap().fill("K", "3", "", ""), Filled { head: "K3".into(), counter: None });
    // A whole expression around the names.
    let f = TagFormat::parse("if row = \"A\" { letter } else { lower(letter) & row }").unwrap();
    assert_eq!(f.fill("K", "1", "1", "B").head, "kB");
    assert!(f.by_place() && f.has(Field::Row) && !f.has(Field::N));
    assert!(!TagFormat::parse("letter & n").unwrap().by_place());
}

#[test]
fn formats_that_cannot_give_tags_are_refused() {
    let refused = |s: &str| TagFormat::parse(s).unwrap_err();
    assert!(refused("page & n").contains("letter"));
    assert!(refused("letter & n & n").contains("once"));
    assert!(refused("letter & (n + 1)").contains("pad(n, width)"));
    assert!(refused("letter & name").contains("name"));
    assert!(refused("letter & \"-\" & n").contains('-'));
    assert!(refused("letter & \" \"").contains(' '));
    assert!(refused("{letter}-{n}").contains('-'));
    assert!(TagFormat::parse("letter & (").is_err());
}
