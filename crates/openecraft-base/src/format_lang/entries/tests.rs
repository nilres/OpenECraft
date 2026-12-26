use super::*;

const IO: &str = "-- the points of a card\neach point in sort(device_functions[plc.address <> \"\"], plc.address)\naddress:      point.plc.address\nlocation:     link(point.function.position,\n                   point)";

#[test]
fn a_list_is_what_is_counted_and_the_parts_of_an_entry() {
    assert!(is_list(IO) && is_list("each x in target"));
    assert!(!is_list("each") && !is_list("each.x") && !is_list("eachx in y") && !is_list("-- each x in y\nname") && !is_list(""));
    let l = parse_list(IO).unwrap();
    assert_eq!(l.levels.len(), 1);
    assert_eq!(l.levels[0].name, "point");
    assert_eq!(l.parts.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(), ["address", "location"]);
    // Every place is that of the whole text.
    for (_, c) in l.clauses() {
        assert_eq!(c.text.len(), IO.len());
        for (at, level) in &c.counted {
            assert_eq!((&IO[*at..*at + 5], *level), ("point", 0));
        }
    }
    assert_eq!(l.part("location").unwrap().counted.len(), 2);
    assert_eq!(l.part("location").unwrap().text.trim(), "link(point.function.position,\n                   point)");
}

#[test]
fn a_key_names_the_innermost_step_it_reads() {
    let l = parse_list("each p in connection_points\neach t in p.target\nkey: p.name\ndevice: t.device.tag").unwrap();
    assert!(l.levels[0].key.is_some() && l.levels[1].key.is_none());
    let l = parse_list("each p in connection_points\neach t in p.target\nkey: p.name & t.name\ndevice: t.device.tag").unwrap();
    assert!(l.levels[0].key.is_none() && l.levels[1].key.is_some());
}

#[test]
fn a_named_value_of_a_call_is_no_statement() {
    let l = parse_list("each p in connection_points\ntext: style(p.name,\n  bold: true,\n  color: \"#c00000\")\nother: 1 é").map(|_| ());
    assert!(l.is_err(), "é is no expression");
    let l = parse_list("each p in connection_points\ntext: style(p.name,\n  bold: true)").unwrap();
    assert_eq!(l.parts.len(), 1);
}

#[test]
fn what_is_wrong_with_a_list_is_said_where_it_is() {
    let e = |text: &str| parse_list(text).map(|_| ()).unwrap_err();
    assert_eq!(e("each p in target").message, "The list has no part, such as text: p");
    assert_eq!(e("each p in target\na: p\na: p").message, "a is there twice");
    assert_eq!(e("each p in target\neach p in target\na: p").message, "p is there twice");
    assert_eq!(e("each p in target\na: p\neach q in target").message, "each q stands after a part: what is counted comes first");
    assert_eq!(e("each if in target\na: 1").message, "if is a word of the language and cannot be a name here");
    assert_eq!(e("each p in target\nkey: name\na: p").message, "The key reads nothing that is counted, such as p.name");
    assert_eq!(e("each p in target\na:\nb: p").message, "a has no expression");
    assert!(e("each p of target\na: p").message.contains("each"));
    // `each` alone on its line: a list to `is_list`, but nothing is counted.
    for text in ["each\nkey: 3", "each\nx: 3", "each\neach p in target\na: p"] {
        assert!(is_list(text) && e(text).message.contains("each"), "{text}");
    }
    let text = "each p in target\na: p +";
    assert!(e(text).span.start >= 17, "{:?}", e(text));
    assert!(parse_list("each a in x\neach b in x\neach c in x\neach d in x\neach f in x\nt: a").is_err());
}

#[test]
fn the_key_of_an_entry_is_read_as_it_is_written() {
    for (at, part) in [(vec![At::Number(2)], "address"), (vec![At::Number(4), At::Number(2)], "device"), (vec![At::Name("a\"b\\ ]é".into()), At::Number(1)], "x_1")] {
        let text = entry_text(&at, part);
        assert_eq!(split_entry(&text), Some((at, part)), "{text}");
    }
    assert_eq!(entry_text(&[At::Name("14".into()), At::Number(2)], "device"), "[\"14\", 2].device");
    for bad in ["", "[2]", "[].a", "[0].a", "[1.5].a", "[1,].a", "[1].a.b", "[1].a ]", "[x].a", "2].a"] {
        assert_eq!(split_entry(bad), None, "{bad}");
    }
}
