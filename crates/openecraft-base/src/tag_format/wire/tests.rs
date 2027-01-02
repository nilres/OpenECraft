use super::*;
use crate::format_lang::{ResolveError, Step};

/// Page 3, column 4, row B, nothing else known but `source.tag`.
struct Place;

impl Resolve for Place {
    fn path(&mut self, steps: &[Step]) -> Result<Value, ResolveError> {
        let names: Vec<&str> = steps.iter().map(|s| s.name.as_str()).collect();
        Ok(Value::Text(match names.join(".").as_str() {
            "page" => "3".into(),
            "column" => "4".into(),
            "row" => "B".into(),
            "source.tag" => "-K1".into(),
            "potential.voltage" => return Err(ResolveError::Unknown),
            _ => String::new(),
        }))
    }
}

fn number(format: &str, n: u64) -> String {
    let filled = WireFormat::parse(format).unwrap().fill(&mut Place);
    filled.head + &filled.counter.map(|(count, after)| count.text(n) + &after).unwrap_or_default()
}

#[test]
fn a_format_reads_the_place_of_a_connection() {
    assert_eq!(number("page & \".\" & column & row & \"-\" & n", 7), "3.4B-7");
    assert_eq!(number("", 7), "7");
    assert_eq!(number("source.tag & \":\" & pad(n, 3, \"_\")", 7), "-K1:__7");
    assert_eq!(number("join(\"/\", page, potential, column) & \"/\" & n", 1), "3/4/1", "an empty value takes its separator with it");
    assert_eq!(number("pad(page, 3) & hide_if(column, column = \"4\") & n", 1), "0031");
    assert_eq!(number("potential.voltage & \"W\" & n", 1), "W1", "what fails writes nothing");
}

#[test]
fn a_counter_has_letters_of_its_own() {
    let own = [1, 2, 3, 4, 5, 6, 7, 12, 13].map(|n| number("alpha(n, \"AKS\")", n));
    assert_eq!(own, ["A", "K", "S", "AA", "AK", "AS", "KA", "SS", "AAA"]);
    for bad in ["", "A", "AKA", "AKa", "A K", "AK1", "A-K", "AÄ"] {
        assert!(WireFormat::parse(&format!("alpha(n, \"{bad}\")")).unwrap_err().contains("A to Z"), "{bad}");
    }
    let count = WireFormat::parse("alpha(n, \"AKS\")").unwrap().fill(&mut Place).counter.unwrap().0;
    for n in [1, 3, 4, 39, 40, 1000, u64::MAX] {
        assert_eq!(count.number(&count.text(n)), Some(n));
    }
    assert_eq!((count.number("AB"), count.number("")), (None, None));
}

#[test]
fn the_text_without_its_counter() {
    let bare = |s: &str| WireFormat::parse(s).unwrap().fill(&mut Place).bare;
    assert_eq!(bare("page & \".\" & n"), "3");
    assert_eq!(bare("page & \".\" & n & row"), "3B");
    assert_eq!(bare("page & n"), "3");
    assert_eq!(bare("\"W\" & n"), "");
    assert!(WireFormat::parse("page & \".\" & n").unwrap().has_text());
    assert!(!WireFormat::parse("\"W\" & n").unwrap().has_text());
    assert!(!WireFormat::parse("page & row").unwrap().counts());
}

#[test]
fn formats_that_cannot_number_are_refused() {
    let refused = |s: &str| WireFormat::parse(s).unwrap_err();
    assert!(refused("letter & n").contains("letter"));
    assert!(refused("source & n").contains("source"));
    assert!(refused("device.tag & n").contains("device.tag"));
    assert!(refused("n & n").contains("once"));
    assert!(refused("page & (n + 1)").contains("pad(n, width)"));
    assert!(refused("pad(n, 3, \"x\")").contains('x'));
    assert!(WireFormat::parse("{page}.{n}").is_err(), "the placeholders in braces are no expression");
    for old in ["{page}/{column}", "{page} - {row}", "{column}.{page}"] {
        assert!(refused(old).contains("{page}"), "{old}");
    }
    // Blocks of the language and braces in a text stay.
    for block in ["{page}", "{page} & \"/\" & n", "if page = \"3\" {row} else {column}", "\"{page}/{n}\""] {
        assert!(WireFormat::parse(block).is_ok(), "{block}");
    }
}

#[test]
fn placeholders_become_an_expression() {
    for (old, new) in [
        ("{page}.{column}{row}-{n}", "page & \".\" & column & row & \"-\" & n"),
        ("W", "\"W\""),
        ("{potential}{bogus} \"{n}\"", "potential & \"{bogus} \\\"\" & n & \"\\\"\""),
        ("", ""),
    ] {
        assert_eq!(from_placeholders(old), new);
    }
    assert_eq!(number(&from_placeholders("{page}.{column}{row}-{n}"), 7), "3.4B-7");
}
