use super::*;
use crate::manifest::{Bridge, Connection, Page, PlacedPart, Structure};
use openecraft_import::model;

/// Two terminals `-X1:3`, a relay with the points A1 and A2 and a wire from each; the names are texts beside them.
const PAGE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 420 297"><title>1</title>
<g id="transformation" transform="matrix(1 0 0 -1 0 297)">
<path d="M100 100L100 140"/><path d="M110 100L110 120L130 120"/><path d="M110 120L110 140"/><path d="M10 10L20 10"/>
<g><desc>Frame</desc><rect x="0" y="0" width="420" height="297"/></g>
<g id="Id17_1"><title>-K1</title><path d="M95 90L115 90L115 100L95 100z"/><text transform="translate(101 98) scale(1,-1)">A1</text><text transform="translate(111 98) scale(1,-1)">A2</text></g>
<g id="Id17_2"><title>-X1:3</title><circle cx="100" cy="141" r="1"/></g>
<g id="Id17_3"><title>-X1:4</title><circle cx="110" cy="141" r="1"/></g>
<g id="Id17_4"><title>-X1:4</title><circle cx="131" cy="120" r="1"/></g>
</g></svg>"##;

fn function(number: u64, tag: &str, device: &str) -> Function {
    Function { row: number as i64, class: FUNCTION, number, tag: tag.into(), device: device.into(), ..Default::default() }
}

fn terminal_at(number: u64, name: &str) -> Function {
    let parts = vec![PlacedPart { number: "ACME.4".into(), ..Default::default() }];
    Function { terminal: name.into(), definition: [TERMINAL, 1, 1], parts, ..function(number, &format!("-X1:{name}"), "-X1") }
}

fn connection(row: i64, from: &str, to: &str) -> Connection {
    Connection { row, from: from.into(), to: to.into(), colour: "BK".into(), ..Default::default() }
}

fn manifest() -> Manifest {
    let relay = Function { points: vec!["A1".into(), "A2".into()], main: true, text: "Pump on".into(), ..function(1, "-K1", "-K1") };
    Manifest {
        pages: vec![Page { name: "1".into(), number: "1".into(), full_name: "=A&B/1".into(), function: "A".into(), document: "B".into(), drawing: Some("items/1.svg".into()), ..Default::default() }],
        functions: vec![relay, terminal_at(2, "3"), terminal_at(3, "4"), terminal_at(4, "4")],
        connections: vec![connection(10, "-K1:A1", "-X1:3"), connection(11, "-K1:A2", "-X1:4")],
        structures: vec![Structure { full_name: "=A".into(), name: "A".into(), description: "Plant".into(), ..Default::default() }],
        ..Default::default()
    }
}

fn source(m: &Manifest, page: &str) -> Source {
    let files: Files = [("items/1.svg".to_string(), page.as_bytes().to_vec())].into_iter().collect();
    let mut export = Export::new(&files, m);
    export.run();
    export.finish()
}

fn node(id: &str, pin: usize) -> Node {
    (format!("0:17_{id}"), pin)
}

fn found<'a>(s: &'a Source, id: &str) -> Option<&'a model::Connection> {
    s.connections.iter().find(|c| c.id == id)
}

#[test]
fn a_page_gets_its_symbols_names_and_wires() {
    let s = source(&manifest(), PAGE);
    let page = &s.pages[0];
    assert_eq!((page.full_name().as_str(), page.frame.as_str(), page.placements.len()), ("=A&B/1", "EPLAN 1", 4));
    let relay = &page.placements[0];
    assert_eq!((relay.tag.as_str(), &relay.pin_names[..], relay.function_text.as_str(), relay.main), ("-K1", &["A1".to_string(), "A2".to_string()][..], "Pump on", Some(true)));
    assert_eq!((page.placements[1].tag.as_str(), page.placements[1].label.as_str()), ("-X1", "3"));
    let c = found(&s, "C10").unwrap();
    assert_eq!((&c.a, &c.b, c.drawn), (&node("1", 0), &node("2", 0), true));
    let wire = page.wires.iter().find(|w| w.connection == "C10").unwrap();
    assert_eq!((&wire.points[..], wire.color.as_str()), (&[(100.0, 197.0), (100.0, 157.0)][..], "BK"));
    // A line that joins nothing is a drawing.
    assert_eq!((page.shapes.len(), page.wires.len()), (1, 4));
    assert_eq!(s.structures.iter().find(|s| s.aspect == "Function").map(|s| (s.identifier.as_str(), s.description.as_str())), Some(("A", "Plant")));
}

#[test]
fn a_terminal_that_may_be_one_of_two_is_not_connected() {
    // Both terminals 4 are at the wire of A2, and no connection of the source joins them.
    let s = source(&manifest(), PAGE);
    assert!(found(&s, "C11").is_none());
    assert!(s.raw["eplan:connections_not_placed"].get("C11").is_some());
    assert!(s.losses.iter().any(|l| l.kind == model::LossKind::Ambiguous && l.text.starts_with("connection to one of several")));
    // The drawing says it where only one of them is.
    let page = PAGE.replace(r#"<path d="M110 100L110 120L130 120"/>"#, r#"<path d="M110 100L110 120"/>"#);
    assert_eq!(found(&source(&manifest(), &page), "C11").map(|c| c.b.clone()), Some(node("3", 0)));
    // One the source joins with the other is no question either.
    let mut m = manifest();
    m.connections.push(connection(12, "-X1:4", "-X1:4"));
    let s = source(&m, PAGE);
    assert!(found(&s, "C11").is_some());
    assert_eq!(found(&s, "C12").map(|c| (c.a.clone(), c.b.clone())), Some((node("3", 0), node("4", 0))));
}

#[test]
fn wires_of_several_nets_drawn_as_one_join_nothing() {
    let mut m = manifest();
    m.functions.truncate(3);
    let page = PAGE.replace(r#"<path d="M10 10L20 10"/>"#, r#"<path d="M100 110L110 110"/>"#);
    let s = source(&m, &page);
    assert!(s.pages[0].wires.is_empty() && s.losses.iter().any(|l| l.kind == model::LossKind::GraphicOnly));
    assert_eq!(found(&s, "C10").map(|c| (c.drawn, c.b.clone())), Some((false, node("2", 0))));
}

#[test]
fn a_bridge_joins_its_terminals_and_each_terminal_is_a_piece() {
    let mut m = manifest();
    m.functions.truncate(3);
    m.connections.push(connection(12, "-X1:3", "-X1:4"));
    m.strips.insert("-X1".into(), vec!["4".into(), "3".into()]);
    m.bridges.push(Bridge { strip: "-X1".into(), terminals: ["3".into(), "4".into()], connection: 2, wire: true });
    let s = source(&m, PAGE);
    let strip = &s.strips["-X1"];
    assert_eq!((strip.terminals.concat(), strip.jumpers.concat().concat(), strip.jumper_kinds[&0].as_str()), ("34".into(), "34".into(), "Wire"));
    assert!(!found(&s, "C12").unwrap().source.contains_key("kind"));
    let device = &s.devices["-X1"];
    assert_eq!((&device.parts[..], &device.totals[..]), (&[("ACME.4".to_string(), 2.into())][..], &["ACME.4".to_string()][..]));
    assert_eq!(s.parts["ACME.4"]["manufacturer"], "ACME");
}

#[test]
fn the_whole_goes_into_a_project() {
    let (project, _) = openecraft_import::output::project(&source(&manifest(), PAGE)).unwrap();
    assert_eq!((project.pages.len(), project.pages[0].symbols.len()), (1, 4));
}

/// A cabinet of 600 × 800 × 200 mm on a plinth of 100 mm; plate, rail and relay behind each other towards -y.
#[test]
fn a_layout_space_is_an_enclosure_seen_from_the_front() {
    let object = |class: u32, number: u64, definition: [u32; 3], name: &str, tag: &str| Function { class, definition, definition_name: name.into(), ..function(number, tag, tag) };
    let mut m = manifest();
    let relay = Function { parts: vec![PlacedPart { number: "ACME.K".into(), ..Default::default() }], ..object(180, 23, [8, 1, 1], "Item", "-K1") };
    m.functions.extend([object(180, 20, [15100, 5, 1], "Plinth", "-U1"), object(180, 21, [15100, 3, 1], "Mounting plate", "-U1"), object(178, 22, [0; 3], "Rail", ""), relay]);
    m.spaces.push(crate::manifest::Space { name: "Cabinet".into(), location: "S1".into(), file: Some("items/1.e3d".into()), ..Default::default() });
    let parts = [
        (180, 20, [0.0, 0.0, -100.0], [600.0, 200.0, 100.0]),
        (180, 21, [0.0, 190.0, 0.0], [600.0, 10.0, 800.0]),
        (178, 22, [100.0, 180.0, 400.0], [300.0, 10.0, 35.0]),
        (180, 23, [150.0, 100.0, 380.0], [20.0, 80.0, 90.0]),
    ];
    let files: Files = [("items/1.svg".to_string(), PAGE.as_bytes().to_vec()), ("items/1.e3d".to_string(), crate::e3d::boxes(&parts))].into_iter().collect();
    let mut export = Export::new(&files, &m);
    export.run();
    let out = export.finish();
    let e = &out.enclosures[0];
    assert_eq!((e.name.as_str(), e.width, e.height, e.source["plinth"].as_f64()), ("+S1", 600.0, 800.0, Some(100.0)));
    let found: Vec<_> = e.parts.iter().map(|t| (t.kind.as_str(), t.at, t.z, t.tag.as_str())).collect();
    assert_eq!(found, [("MountingPlate", (0.0, 0.0), -10.0, ""), ("Rail", (100.0, 365.0), 0.0, ""), ("Device", (150.0, 330.0), 10.0, "-K1")]);
    assert_eq!(out.parts["ACME.K"]["model_3d"]["vertices"].as_array().map(Vec::len), Some(8));
}
