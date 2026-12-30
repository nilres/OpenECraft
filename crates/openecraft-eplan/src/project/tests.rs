use super::*;
use crate::eod::{files, Tables};

/// Properties of an object, one after the other.
#[derive(Default)]
struct Props(Vec<u8>);

impl Props {
    fn raw(mut self, id: u16, value: &[u8]) -> Props {
        self.0.extend(id.to_le_bytes());
        self.0.extend(value);
        self
    }

    fn text(self, id: u16, t: &str) -> Props {
        self.raw(id, &[t.as_bytes(), &[0]].concat())
    }

    fn short(self, id: u16, n: u16) -> Props {
        self.raw(id, &n.to_le_bytes())
    }

    fn named(self, id: u16, class: u16, object: u32) -> Props {
        self.raw(id, &[&class.to_le_bytes()[..], &object.to_le_bytes()].concat())
    }

    fn at(self, id: u16, v: &[f64]) -> Props {
        self.raw(id, &v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>())
    }

    /// Texts with their number and index.
    fn list(self, id: u16, texts: &[(u16, u16, &str)]) -> Props {
        let mut v: Vec<u8> = texts.iter().flat_map(|(n, i, t)| [&n.to_le_bytes()[..], &i.to_le_bytes(), t.as_bytes(), &[0]].concat()).collect();
        v.extend([0xFF, 0xFF]);
        self.raw(id, &v)
    }

    fn object(self, id: u16, class: u16, inner: Props) -> Props {
        self.raw(id, &[&class.to_le_bytes()[..], &inner.0, &[0xFF, 0xFF]].concat())
    }
}

fn props() -> Props {
    Props::default()
}

fn page(name: &[(u16, u16, &str)], texts: &[(u16, u16, &str)]) -> Vec<u8> {
    props().list(PAGE_NAME, name).list(TEXTS, texts).0
}

fn project(tables: &Tables) -> Project {
    Project::read(&files(tables), "")
}

#[test]
fn pages_have_a_name_a_title_and_a_scale() {
    let p = project(&[
        (
            "Page",
            vec![
                (1, 4, page(&[(1100, 0, "S1"), (1101, 0, "7"), (1500, 0, "EFS"), (11012, 0, "2"), (11013, 0, "a")], &[(11011, 0, "en_US@Feed;de_DE@{{Einspeisung}};"), (11048, 0, "2,5")])),
                (2, 4, page(&[(11012, 0, "3")], &[(11048, 0, "1:x")])),
                // Only references to the parts of its name, the first is to nothing.
                (3, 4, props().named(0xEE35, 6, 8).named(0xEE37, 6, 9).0),
                (4, 4, props().0),
            ],
        ),
        ("Location", vec![(9, 6, props().short(0xEAB1, 1100).text(0xEAB2, "S2").0)]),
    ]);
    let a = p.pages.get(1).unwrap();
    assert_eq!((a.plant.as_str(), a.document.as_str(), a.number.as_str(), a.title.as_str(), a.scale), ("S1.7", "EFS", "2.a", "Einspeisung", 2.5));
    let b = p.pages.get(2).unwrap();
    assert_eq!((b.number.as_str(), b.scale, b.odd_scale.as_deref()), ("3", 1.0, Some("1:x")));
    let c = p.pages.get(3).unwrap();
    assert_eq!((c.plant.as_str(), c.unnamed), ("S2", true));
    assert_eq!(p.pages_left_out, [(4, LeftOut::Unnamed)]);
}

#[test]
fn a_function_has_its_tag_place_and_terminals() {
    let tag = [(1100, 0, "B1"), (1101, 0, "LA1"), (20013, 0, "X"), (20014, 0, "1"), (20015, 0, "2"), (20017, 0, "S"), (20018, 0, "3")];
    let texts = [
        (20030, 0, "5"),
        (20100, 0, "ABC.1"),
        (20100, 1, "ABC.2"),
        (20102, 1, "2,5"),
        (20105, 1, "1"),
        (20350, 1, "1/0"),
        (20367, 0, "7"),
        (20228, 0, "1"),
    ];
    let place = props().at(0xED5A, &[50.0, 25.0]);
    let f = props().list(TAG, &tag).list(TEXTS, &texts).named(0xEBF2, 4, 1).object(0xEF11, 63, place).at(0xEB1E, &[0.0, 5.0]).at(0xEB1F, &[10.0, 20.0]).text(0xEB19, "a").text(0xEB19, "b");
    let line = |t: &str| props().named(0xEB2B, FUNCTION, 5).named(0xEB2E, POTENTIAL, 8).short(0xEB2F, 1).text(0xFA03, t).0;
    let read = |t: &str| {
        let f = f.0.clone();
        project(&[("Page", vec![(1, 4, page(&[(11012, 0, "1")], &[(11048, 0, "5")]))]), ("Function", vec![(5, 17, f)]), ("Connection", vec![(6, 18, line(t))])])
    };
    let p = read("=B1.LA1-X1.2-S3:5");
    let f = p.functions.get(5).unwrap();
    assert_eq!((f.tag.as_str(), f.pos, f.frame), ("=B1.LA1-X1.2-S3", Some((10.0, 5.0)), Some([0.0, 1.0, 2.0, 4.0])));
    assert_eq!((f.pins.clone(), f.main, f.has_place), (vec!["a".to_string(), "b".into()], true, true));
    assert_eq!((f.terminal.name.as_str(), f.terminal.position, f.terminal.additional, f.terminal.partial, f.terminal.bridge.as_str()), ("5", Some(7), Some(true), None, "1/0"));
    assert_eq!(f.parts, [("ABC.1".to_string(), 1, Count::Missing), ("ABC.2".into(), 1, Count::Fraction)]);
    assert_eq!(f.parts_hidden, 1);
    let c = p.connections.get(6).unwrap();
    assert_eq!(c.ends, [Some(End { kind: EndKind::Function, id: 5, pin: 0 }), Some(End { kind: EndKind::Potential, id: 8, pin: 1 })]);
    // The texts of the connections show how the levels are separated.
    assert_eq!(read("=B1=LA1-X1.2-S3:5").functions.get(5).unwrap().tag, "=B1=LA1-X1.2-S3");
    assert_eq!(p.functions.get(99), None);
}

#[test]
fn definitions_of_a_cable_on_several_sheets_are_one_cable() {
    let cable = |texts: &[(u16, u16, &str)]| props().list(TAG, &[(20013, 0, "W"), (20014, 0, "1")]).list(TEXTS, texts);
    let conductor = |color: &str| props().named(0xEE67, FUNCTION, 2).list(TEXTS, &[(31004, 0, color)]).0;
    let second = cable(&[(20040, 0, "OTHER"), (20043, 0, "1,5")]).raw(0xEB16, &[1]).0;
    let p = project(&[("Function", vec![(1, 17, second), (2, 17, cable(&[(20040, 0, "NYM-J"), (20042, 0, "3")]).0), (8, CONDUCTOR, conductor("BN")), (7, CONDUCTOR, conductor("BU"))])]);
    let [c] = &p.cables[..] else { panic!("{:?}", p.cables) };
    assert_eq!((c.tag.as_str(), c.kind.as_str(), c.conductors.as_str(), c.section.as_str()), ("-W1", "NYM-J", "3", "1,5"));
    assert_eq!((c.functions.clone(), c.conductor_ids.clone()), (vec![2, 1], vec![7, 8]));
    assert_eq!(p.functions.get(7).unwrap().cable.color, "BU");
}

#[test]
fn parts_with_templates_contents_and_accessories() {
    let template = |index: u16, pins: &[(u16, u16, &str)]| props().short(0xEA64, index).list(TEXTS, pins).short(0xEFC5, 201).short(0xEFC6, index);
    let part = props()
        .list(TEXTS, &[(22001, 0, "ABC.1"), (22004, 0, "de_DE@Schütz;"), (22013, 0, "45,5"), (22012, 0, "0")])
        .object(0xEA65, 99, template(2, &[(21000, 1, "14"), (21000, 0, "13")]))
        .object(0xEA65, 99, template(1, &[(21000, 0, "A1"), (21000, 1, "A2")]))
        .object(0xF261, 5, props().list(TEXTS, &[(21009, 0, "LIST"), (19756, 0, "1")]))
        .0;
    let list = props().text(0xF259, "LIST").object(0xF597, 5, props().list(TEXTS, &[(35512, 0, "ABC.9")])).0;
    let used = props().named(0xEF57, FUNCTION, 5).text(0xEF59, "ABC.1").0;
    let p = project(&[("Article", vec![(1, 117, part.clone()), (2, 117, list), (3, 117, part)]), ("ArticleRef", vec![(4, 68, used)])]);
    let [a] = &p.parts[..] else { panic!("{:?}", p.parts) };
    assert_eq!((a.descriptions[0].as_str(), a.width, a.height), ("Schütz", Some(45.5), None));
    assert_eq!(a.templates.iter().map(|t| (t.definition.1, t.pins.join(","))).collect::<Vec<_>>(), [(Some(1), "A1,A2".to_string()), (Some(2), "13,14".into())]);
    assert_eq!((a.accessories[0].number.as_str(), a.accessories[0].required), ("LIST", true));
    assert_eq!(p.accessory_lists[0].1[0].number, "ABC.9");
    assert_eq!((p.part_refs[0].function, p.part_refs[0].number.as_str()), (Some(5), "ABC.1"));
}

#[test]
fn the_parts_of_an_assembly_can_be_objects_of_their_own() {
    let item = |number: &str, count: u32| props().text(0xF0A1, number).raw(0xF0A3, &count.to_le_bytes());
    let part = props().list(TEXTS, &[(22001, 0, "ABC.1")]).object(0xF25C, 85, item("ABC.2", 3)).object(0xF25C, 85, item("ABC.3", 1)).0;
    let p = project(&[("Article", vec![(1, 117, part)])]);
    assert_eq!(p.parts[0].contents, [("ABC.2".to_string(), 3), ("ABC.3".into(), 1)]);
}

#[test]
fn texts_and_numbers() {
    assert_eq!(in_language("de_DE@Motor;es_ES@Motor es;", Some("es_ES")), "Motor es");
    assert_eq!(in_language("de_DE@Motor;es_ES@ ;", Some("es_ES")), "Motor");
    assert_eq!(in_language("en_US@Pump;fr_FR@Pompe", None), "Pump");
    assert_eq!(in_language("a {{b}} {{c", None), "a b {{c");
    // Only a language code before the sign makes it a text of a language.
    assert_eq!(in_language("Motor @ 50 Hz", None), "Motor @ 50 Hz");
    assert_eq!(in_language("de_DE@Motor @ 50 Hz; 400 V;en_US@Pump;", None), "Motor @ 50 Hz; 400 V");
    assert_eq!(["", "3", "5,0", "0", "2,5", "2,5 m", "-1"].map(count), [
        (1, Count::Missing),
        (3, Count::Whole),
        (5, Count::Whole),
        (0, Count::Zero),
        (1, Count::Fraction),
        (1, Count::Odd),
        (1, Count::Odd)
    ]);
}

#[test]
fn properties_of_the_project_and_its_language() {
    let xml = br#"<?xml version="1.0"?><p><v id="10013" index="0">4711</v><v id="10013">x</v><v id="10014" index="1">no</v><g><v id="10015"> Works </v></g></p>"#;
    let setting = |name: &str, value: &str| [&[0xFF, 0xFF, 0x61, 0xEA, 1, 2, 0xDF, 0xFF][..], name.as_bytes(), &[0, 0xF2, 0xFF], value.as_bytes(), &[0]].concat();
    let settings = [setting("TRANSLATEGUI.DISPLAYED_LANGUAGES", "x;es_ES;en_US;"), setting("PartsListGui.DissectAssemblies", "1")].concat();
    let files: Files = [("a.edb/ProjectInfo.xml".to_string(), xml.to_vec()), ("a.edb/Settings.xdb/Setting.eod".into(), settings)].into_iter().collect();
    let p = Project::read(&files, "a.edb/");
    assert_eq!((p.info.get("10013").map(String::as_str), p.info.get("10014"), p.info.get("10015").map(String::as_str)), (Some("4711"), None, Some("Works")));
    assert_eq!(p.language.as_deref(), Some("es_ES"));
    let s = settings::read(&files, "a.edb/");
    assert_eq!(settings::assemblies(&files, "a.edb/", &s).apart, Some(true));
}
