use super::*;
use crate::rows;
use openecraft_core::index::Index;
use openecraft_core::forms::{ReportRoot, ViewDef};

fn line(property: &str, operator: Operator, value: &str) -> Criterion {
    Criterion { property: property.into(), operator, value: value.into(), ..Default::default() }
}

fn all(lines: Vec<Line>) -> Criteria {
    Criteria { lines, ..Default::default() }
}

fn any(lines: Vec<Line>) -> Criteria {
    Criteria { any: true, ..all(lines) }
}

#[test]
fn the_lines_are_read_back_from_their_expression() {
    let all = [
        line("device.location", Operator::Is, "CAB1"),
        line("device.tag", Operator::Is, "-K*; -Q?"),
        line("device.description", Operator::Contains, "pump \"a\""),
        Criterion { not: true, ..line("device.rated_power", Operator::Greater, "2 kW") },
        line("device.rated_current", Operator::Less, "10"),
        Criterion { not: true, ..line("device.description", Operator::Empty, "") },
        Criterion { language: "de".into(), ..line("device.description", Operator::Greater, "3") },
    ];
    for any in [false, true] {
        for n in 1..=all.len() {
            for from in 0..=all.len() - n {
                let c = Criteria { lines: all[from..from + n].iter().cloned().map(Line::One).collect(), any: any && n > 1, off: false };
                let read = Criteria::read(&c.expression()).unwrap_or_else(|| panic!("{}", c.expression()));
                assert_eq!(read, c, "{}", c.expression());
            }
        }
    }
    assert_eq!(Criteria::read(""), Some(Criteria::default()));
}

#[test]
fn an_expression_that_is_no_lines_stays_one() {
    for filter in ["count(device.parts) > 1", "device.tag & \"x\"", "if true { true }", "is_empty(device.tag) and (is_empty(device.location) or count(device.parts) > 1)", "false or is_empty(device.tag)", "device.parts &"] {
        assert_eq!(Criteria::read(filter), None, "{filter}");
    }
}

#[test]
fn a_line_without_a_property_or_a_value_says_nothing() {
    let c = all([line("", Operator::Contains, "x"), line("device.tag", Operator::Contains, " "), line("device.tag", Operator::Is, "-K1")].map(Line::One).to_vec());
    assert_eq!(c.expression(), "ilike(device.tag, \"-K1\")");
}

#[test]
fn the_lines_keep_the_devices_they_say() {
    let mut prj = openecraft_core::sample::demo_project();
    openecraft_core::properties::set(&mut prj, &openecraft_core::properties::Object::Device("-K1".into()), "device.rated_voltage", "24").unwrap();
    openecraft_core::properties::set(&mut prj, &openecraft_core::properties::Object::Device("-Q1".into()), "device.rated_voltage", "400").unwrap();
    let kept = |lines: Vec<Criterion>, any| {
        let def = ViewDef { name: "x".into(), root: ReportRoot::Device, filter: Criteria { lines: lines.into_iter().map(Line::One).collect(), any, off: false }.expression(), ..Default::default() };
        let found = rows(&prj, &Index::build(&prj), &def).unwrap();
        // Only a comparison may meet a value it cannot read, which is told.
        assert!(found.error.is_none() || def.filter.contains(" > "), "{}: {:?}", def.filter, found.error);
        found.rows.iter().map(|r| match &r.object {
            openecraft_core::properties::Object::Device(tag) => tag.clone(),
            o => format!("{o:?}"),
        }).collect::<Vec<_>>()
    };
    let everything = kept(Vec::new(), false).len();
    assert_eq!(kept(vec![line("device.tag", Operator::Is, "-k1")], false), ["-K1"], "in any case");
    assert_eq!(kept(vec![line("device.tag", Operator::Is, "-K1; -Q1")], false).len(), 2);
    let not = Criterion { not: true, ..line("device.tag", Operator::Is, "-K1") };
    assert_eq!(kept(vec![not], false).len(), everything - 1);
    assert_eq!(kept(vec![line("device.tag", Operator::Is, "-K1"), line("device.tag", Operator::Is, "-Q1")], true).len(), 2);
    assert_eq!(kept(vec![line("device.tag", Operator::Contains, "K"), line("device.rated_voltage", Operator::Less, "50 V")], false), ["-K1"]);
    // Devices without the value, or with a range of a data sheet, do not count as greater.
    let greater = kept(vec![line("device.rated_voltage", Operator::Greater, "50 V")], false);
    assert!(greater.contains(&"-Q1".to_string()) && !greater.contains(&"-K1".to_string()) && greater.len() < everything);
}

#[test]
fn brackets_and_lines_switched_off_are_read_back() {
    let one = |tag: &str| Line::One(line("device.tag", Operator::Contains, tag));
    let off = |tag: &str| Line::One(Criterion { off: true, ..line("device.tag", Operator::Contains, tag) });
    let less = || Line::One(line("device.rated_voltage", Operator::Less, "50 V"));
    for c in [
        all(vec![one("a"), Line::Bracket(any(vec![one("b"), one("c")]))]),
        all(vec![Line::Bracket(any(vec![one("a"), one("b")])), Line::Bracket(any(vec![one("c"), less()])), one("d")]),
        any(vec![one("a"), Line::Bracket(all(vec![less(), Line::Bracket(any(vec![one("b"), one("c")]))]))]),
        // A bracket joined as the lines around it stays one behind another line.
        all(vec![one("a"), Line::Bracket(all(vec![one("b"), one("c")]))]),
        all(vec![off("a")]),
        all(vec![off("a"), one("b"), off("c")]),
        any(vec![off("a"), one("b"), off("c")]),
        any(vec![off("a"), off("b")]),
        all(vec![Line::One(Criterion { off: true, not: true, ..line("device.rated_voltage", Operator::Less, "50 V") }), one("a")]),
        any(vec![one("a"), Line::Bracket(all(vec![off("b"), off("c")]))]),
        any(vec![one("a"), Line::Bracket(Criteria { off: true, ..all(vec![one("b"), off("c")]) })]),
        all(vec![Line::Bracket(Criteria { off: true, ..any(vec![one("b"), one("c")]) })]),
    ] {
        let read = Criteria::read(&c.expression()).unwrap_or_else(|| panic!("{}", c.expression()));
        assert_eq!(read, c, "{}", c.expression());
    }
    // A bracket of one line is that line.
    assert_eq!(Criteria::read(&all(vec![one("a"), Line::Bracket(any(vec![one("b")]))]).expression()), Some(all(vec![one("a"), one("b")])));
}

#[test]
fn brackets_count_as_one_line_and_lines_switched_off_have_no_say() {
    let prj = openecraft_core::sample::demo_project();
    let index = Index::build(&prj);
    let tags = |c: Criteria| {
        let def = ViewDef { name: "x".into(), root: ReportRoot::Device, filter: c.expression(), ..Default::default() };
        let found = rows(&prj, &index, &def).unwrap();
        assert!(found.error.is_none(), "{}: {:?}", def.filter, found.error);
        found.rows.iter().map(|r| format!("{:?}", r.object)).collect::<Vec<_>>()
    };
    let is = |v: &str| line("device.tag", Operator::Is, v);
    let off = |v: &str| Line::One(Criterion { off: true, ..is(v) });
    let everything = tags(all(Vec::new()));
    let (k1, q1) = (tags(all(vec![Line::One(is("-K1"))])), tags(all(vec![Line::One(is("-Q1"))])));
    assert!(k1.len() == 1 && q1.len() == 1);
    let either = || Line::Bracket(any(vec![Line::One(is("-K1")), Line::One(is("-Q1"))]));
    let not_q1 = || Line::One(Criterion { not: true, ..is("-Q1") });
    assert_eq!(tags(all(vec![not_q1(), either()])), k1);
    assert_eq!(tags(any(vec![Line::One(is("-Q1")), Line::Bracket(all(vec![not_q1(), either()]))])).len(), 2);
    for joined in [all, any] {
        assert_eq!(tags(joined(vec![off("-Q1"), Line::One(is("-K1"))])), k1);
        assert_eq!(tags(joined(vec![Line::Bracket(joined(vec![off("-Q1")])), Line::One(is("-K1"))])), k1, "a bracket without a line switched on");
        assert_eq!(tags(joined(vec![Line::Bracket(Criteria { off: true, ..all(vec![Line::One(is("-Q1"))]) }), Line::One(is("-K1"))])), k1);
        assert_eq!(tags(joined(vec![off("-Q1"), off("-K1")])), everything, "nothing is asked for");
    }
}

#[test]
fn a_value_of_the_project_finds_the_objects_that_have_it() {
    let demo = openecraft_core::sample::demo_project();
    let mut plant = openecraft_core::sample::example("pump_station").unwrap();
    plant.pages[0].description = "Feed; 50% *spare*".into();
    for (prj, root, property) in [
        (&plant, ReportRoot::Device, "device.tag"),
        (&plant, ReportRoot::Device, "device.location"),
        (&plant, ReportRoot::Device, "device.rated_voltage"),
        (&plant, ReportRoot::Page, "page.description"),
        (&demo, ReportRoot::Cable, "cable.tag"),
        (&demo, ReportRoot::Cable, "cable.type"),
    ] {
        let index = Index::build(prj);
        let def = ViewDef { name: "x".into(), root, filter: "false".into(), ..Default::default() };
        let found = crate::values(prj, &index, None, &Default::default(), &def, property).unwrap();
        assert!(!found.is_empty(), "{property}");
        for (value, count) in found {
            let mut line = line(property, Operator::Is, "");
            line.take(&value);
            assert!(line.asks_for(&value));
            let filter = all(vec![Line::One(line)]).expression();
            let hits = rows(prj, &index, &ViewDef { filter, ..def.clone() }).unwrap().rows.len();
            assert!(hits >= count && count > 0, "{property} {value}: {hits} of {count}");
        }
    }
}

#[test]
fn a_value_is_taken_as_an_alternative_or_in_place_of_the_value() {
    let mut l = line("device.tag", Operator::Is, "K*");
    l.take("-Q1");
    l.take("a;b");
    assert_eq!(l.value, "K*; -Q1; a?b");
    assert!(l.asks_for("a;b") && !l.asks_for("-Q2"));
    l.take("-Q1");
    assert_eq!(l.value, "K*; a?b");
    let mut l = line("device.tag", Operator::Contains, "K");
    l.take("-Q1");
    assert_eq!(l.value, "-Q1");
}

#[test]
fn a_line_asks_in_the_language_it_names() {
    let mut prj = openecraft_core::sample::demo_project();
    prj.languages.source = "en".into();
    prj.languages.targets = vec!["de".into()];
    for (tag, text) in [("-K1", "Feed pump"), ("-Q1", "Main fan")] {
        openecraft_core::properties::set(&mut prj, &openecraft_core::properties::Object::Device(tag.into()), "device.description", text).unwrap();
    }
    prj.languages.set("Feed pump", "de", "Speisepumpe");
    let kept = |c: Criterion| {
        let filter = all(vec![Line::One(line("device.tag", Operator::Is, "-K1; -Q1")), Line::One(c.clone())]).expression();
        let read = Criteria::read(&filter).unwrap_or_else(|| panic!("{filter}"));
        assert_eq!(read.lines[1], Line::One(c));
        let def = ViewDef { name: "x".into(), root: ReportRoot::Device, filter, ..Default::default() };
        let found = rows(&prj, &Index::build(&prj), &def).unwrap();
        assert!(found.error.is_none() && !found.own_reads, "{:?}: the dictionary is no value of the device", found.error);
        found.rows.len()
    };
    let in_german = |operator, value: &str| Criterion { language: "de".into(), ..line("device.description", operator, value) };
    assert_eq!(kept(in_german(Operator::Contains, "speise")), 1);
    assert_eq!(kept(in_german(Operator::Is, "Speise*; Lüfter")), 1);
    assert_eq!(kept(in_german(Operator::Contains, "pump")), 1, "part of the translation too");
    assert_eq!(kept(in_german(Operator::Contains, "feed")), 0);
    assert_eq!(kept(in_german(Operator::Contains, "fan")), 0, "a text without a translation is not taken for one");
    assert_eq!(kept(in_german(Operator::Empty, "")), 1, "but found as missing");
    // Alternatives in two languages are two lines, not one.
    let two = any(vec![Line::One(line("device.description", Operator::Is, "Main fan")), Line::One(in_german(Operator::Is, "Speisepumpe"))]);
    assert_eq!(Criteria::read(&two.expression()), Some(two.clone()));
    assert_eq!(two.languages(), ["de"]);
}
