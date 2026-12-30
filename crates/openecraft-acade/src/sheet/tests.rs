use crate::*;
use acadrust::entities::{AttributeEntity, Insert as Block, Line as DwgLine};
use acadrust::io::dwg::DwgWriter;
use acadrust::tables::{BlockRecord, Layer};
use acadrust::types::Vector3;
use acadrust::{CadDocument, EntityType};
use openecraft_core::netlist::Netlist;

fn at(x: f64, y: f64) -> Vector3 {
    Vector3::new(x, y, 0.0)
}

struct Sheet(CadDocument);

impl Sheet {
    /// A drawing whose wires are on the layers `W*`, in millimetres.
    fn new() -> Sheet {
        let mut s = Sheet(CadDocument::new());
        s.block("WD_M", (0.0, 0.0), &[("WIRELAYS", "W*,RED_*", (0.0, 0.0)), ("UNIT_SCL", "25.4", (0.0, 0.0)), ("FEATURE_SCL", "1", (0.0, 0.0))]);
        s
    }

    fn block(&mut self, name: &str, p: (f64, f64), attributes: &[(&str, &str, (f64, f64))]) {
        if self.0.block_records.get(name).is_none() {
            self.0.block_records.add(BlockRecord::new(name)).unwrap();
        }
        let mut i = Block::new(name, at(p.0, p.1));
        for (tag, value, (x, y)) in attributes {
            let mut a = AttributeEntity::new((*tag).to_owned(), (*value).to_owned());
            a.insertion_point = at(p.0 + x, p.1 + y);
            a.height = 2.5;
            i.attributes.push(a);
        }
        self.0.add_entity(EntityType::Insert(i)).unwrap();
    }

    fn wire(&mut self, layer: &str, a: (f64, f64), b: (f64, f64)) {
        if self.0.layers.get(layer).is_none() {
            self.0.layers.add(Layer::new(layer)).unwrap();
        }
        let mut l = DwgLine::from_points(at(a.0, a.1), at(b.0, b.1));
        l.common.layer = layer.to_owned();
        self.0.add_entity(EntityType::Line(l)).unwrap();
    }

    /// A device with a connection point on its left and one on its right.
    fn device(&mut self, tag: (&str, &str), p: (f64, f64), more: &[(&str, &str)]) {
        let mut a = vec![(tag.0, tag.1, (0.0, 5.0)), ("X4TERM01", "", (0.0, 0.0)), ("X1TERM02", "", (10.0, 0.0)), ("TERM01", "13", (0.0, 1.0)), ("TERM02", "14", (10.0, 1.0))];
        a.extend(more.iter().map(|(t, v)| (*t, *v, (0.0, 0.0))));
        self.block("HCR1", p, &a);
    }

    fn bytes(&self) -> Vec<u8> {
        DwgWriter::write_to_vec(&self.0).unwrap()
    }
}

fn of(sheets: &[Sheet]) -> Source {
    read(sheets.iter().enumerate().map(|(i, s)| (format!("{}.dwg", i + 1), s.bytes())).collect(), "x").unwrap()
}

fn lost<'a>(s: &'a Source, text: &str) -> Vec<&'a Loss> {
    s.losses.iter().filter(|l| l.text.contains(text)).collect()
}

/// The names of the connection points of each net with several.
fn nets(s: &Source) -> Vec<Vec<String>> {
    let (project, _) = openecraft_import::output::project(s).unwrap();
    let list = Netlist::build(&project, true);
    let mut out: Vec<Vec<String>> = list.nets.iter().filter(|n| n.pins.len() > 1).map(|n| {
        let mut names: Vec<String> = n.pins.iter().map(|p| {
            let s = &project.pages[p.page].symbols[p.sym];
            format!("{}:{}", s.tag, s.pins.get(p.pin).map_or("", |n| n.as_str()))
        }).collect();
        names.sort();
        names
    }).collect();
    out.sort();
    out
}

#[test]
fn a_wire_joins_the_points_it_ends_on() {
    let mut s = Sheet::new();
    s.device(("TAG1", "K1"), (50.0, 100.0), &[("DESC1", "Pump"), ("MFG", "ACME"), ("CAT", "R-1")]);
    s.device(("TAG2", "K1"), (100.0, 100.0), &[]);
    s.wire("RED_2.5MM^2", (60.0, 100.0), (100.0, 100.0));
    s.block("WD_WNH", (80.0, 100.0), &[("WIRENO", "17", (0.0, 1.0))]);
    let read = of(&[s]);
    assert_eq!(nets(&read), [["K1:13", "K1:14"]]);
    let wire = &read.pages[0].wires[0];
    assert_eq!((wire.color.as_str(), wire.cross_section.as_str(), wire.number.as_str()), ("RD", "2.5 mm²", "17"));
    assert_eq!(read.pages[0].placements.iter().map(|p| p.main).collect::<Vec<_>>(), [Some(true), Some(false)]);
    assert_eq!(read.devices["K1"].description, "Pump");
    assert_eq!(read.devices["K1"].parts, [("ACME R-1".to_owned(), json!(1))]);
}

#[test]
fn a_crossing_joins_nothing_and_a_tee_does() {
    let mut s = Sheet::new();
    s.device(("TAG1", "K1"), (50.0, 100.0), &[]);
    s.device(("TAG1", "K2"), (100.0, 100.0), &[]);
    s.device(("TAG1", "K3"), (80.0, 140.0), &[]);
    s.wire("WIRES", (60.0, 100.0), (100.0, 100.0));
    // From K3 over the wire without an end on it.
    s.wire("WIRES", (80.0, 140.0), (80.0, 60.0));
    assert_eq!(nets(&of(&[Sheet(s.0.clone())])), [["K1:14", "K2:13"]]);
    s.wire("WIRES", (90.0, 140.0), (90.0, 100.0));
    assert_eq!(nets(&of(&[s])), [["K1:14", "K2:13", "K3:14"]]);
}

#[test]
fn an_end_within_the_trap_distance_belongs_to_its_point() {
    // 0.025 inch are 0.635 mm here.
    let sheet = |gap: f64| {
        let mut s = Sheet::new();
        s.device(("TAG1", "K1"), (50.0, 100.0), &[]);
        s.device(("TAG1", "K2"), (100.0, 100.0), &[]);
        s.wire("WIRES", (60.0 + gap, 100.0), (100.0, 100.0));
        of(&[s])
    };
    assert_eq!(nets(&sheet(0.5)), [["K1:14", "K2:13"]]);
    let apart = sheet(0.8);
    assert_eq!(nets(&apart), Vec::<Vec<String>>::new());
    assert_eq!(lost(&apart, "just beside a connection point").len(), 1);
}

#[test]
fn signals_of_one_name_are_one_net_over_the_pages() {
    let page = |tag: &str| {
        let mut s = Sheet::new();
        s.device(("TAG1", tag), (50.0, 100.0), &[]);
        s.block("HA1S1", (100.0, 100.0), &[("SIGCODE", "L1", (0.0, 1.0)), ("X4TERM01", "", (0.0, 0.0))]);
        s.wire("WIRES", (60.0, 100.0), (100.0, 100.0));
        s
    };
    let read = of(&[page("K1"), page("K2")]);
    assert_eq!(read.pages.len(), 2);
    let joined = nets(&read);
    assert_eq!(joined.len(), 1);
    assert_eq!(joined[0].iter().filter(|n| n.ends_with(":14")).count(), 2);
}

#[test]
fn terminals_are_a_strip_and_count_once_each() {
    let mut s = Sheet::new();
    for (i, n) in ["1", "2"].into_iter().enumerate() {
        s.block("HT0001", (50.0, 100.0 + 10.0 * i as f64), &[("TAGSTRIP", "X1", (0.0, 5.0)), ("TERM01", n, (0.0, 0.0)), ("X4TERM01", "", (0.0, 0.0)), ("X1TERM01", "", (2.0, 0.0)), ("MFG", "ACME", (0.0, 0.0)), ("CAT", "T4", (0.0, 0.0))]);
    }
    let read = of(&[s]);
    assert_eq!(read.strips["X1"].terminals, ["1", "2"]);
    assert_eq!(read.devices["X1"].parts, [("ACME T4".to_owned(), json!(2))]);
    assert_eq!(read.definitions.values().map(|d| d.bridges.clone()).collect::<Vec<_>>(), [vec![(0, 1)]]);
}

#[test]
fn channels_of_a_module_have_their_address() {
    let mut s = Sheet::new();
    s.block("PLCIO", (50.0, 100.0), &[("TAG", "A1", (0.0, 9.0)), ("TAGA01", "I0.0", (0.0, 0.0)), ("DESCB01", "Door", (0.0, 0.0)), ("X4TERM01", "", (0.0, 0.0)), ("TERM01", "", (0.0, 0.0)), ("TAGA02", "I0.1", (0.0, 0.0))]);
    let read = of(&[s]);
    let p = &read.pages[0].placements[0];
    let channel = &read.definitions[&p.definition].plc_channels[0];
    assert_eq!((channel.input, channel.analog, channel.pins.as_slice()), (Some(true), false, &[0][..]));
    assert_eq!((p.values["function.plc_address[1]"].as_str(), p.values["function.plc_comment[1]"].as_str()), (Some("I0.0"), Some("Door")));
    assert_eq!(p.pin_names, ["I0.0"]);
    assert_eq!(lost(&read, "PLC address without a connection point").len(), 1);
}

#[test]
fn a_further_symbol_takes_the_location_of_its_device() {
    let mut s = Sheet::new();
    s.device(("TAG1", "K1"), (50.0, 100.0), &[("INST", "A"), ("LOC", "B")]);
    s.device(("TAG2", "K1"), (100.0, 100.0), &[]);
    s.device(("TAG2", "K9"), (150.0, 100.0), &[]);
    let read = of(&[s]);
    assert_eq!(read.pages[0].placements.iter().map(|p| p.tag.as_str()).collect::<Vec<_>>(), ["=A+B-K1", "=A+B-K1", "K9"]);
    assert_eq!(lost(&read, "without a main symbol").len(), 1);
}

#[test]
fn a_drawing_without_wire_layers_has_no_wires() {
    let mut s = Sheet(CadDocument::new());
    s.device(("TAG1", "K1"), (50.0, 100.0), &[]);
    s.wire("WIRES", (60.0, 100.0), (100.0, 100.0));
    let read = of(&[s]);
    assert!(read.pages[0].wires.is_empty());
    assert_eq!(read.pages[0].shapes.len(), 1);
    assert_eq!(lost(&read, "does not name the layers").len(), 1);
}

#[test]
fn the_project_file_orders_and_describes_the_pages() {
    let sheet = |tag: &str| {
        let mut s = Sheet::new();
        s.device(("TAG1", tag), (50.0, 100.0), &[]);
        s.bytes()
    };
    let project = "*[1]Plant\n===Supply\nB.dwg\n===Motors\nA.dwg\n===Gone\nC.dwg\n";
    let files = vec![("p/a.dwg".to_owned(), sheet("K1")), ("p/b.dwg".to_owned(), sheet("K2")), ("p/plant.wdp".to_owned(), project.into())];
    assert!(is_project(&files));
    let read = read(files, "x").unwrap();
    assert_eq!(read.pages.iter().map(|p| (p.name.as_str(), p.title.as_str())).collect::<Vec<_>>(), [("1", "Supply"), ("2", "Motors")]);
    assert_eq!(read.info["acade.LINE1"], "Plant");
    assert_eq!(lost(&read, "not in the archive")[0].place, "C.dwg");
}

#[test]
fn a_drawing_in_inches_becomes_millimetres() {
    let mut s = Sheet(CadDocument::new());
    s.block("WD_M", (0.0, 0.0), &[("WIRELAYS", "W*", (0.0, 0.0)), ("UNIT_SCL", "1.0", (0.0, 0.0)), ("FEATURE_SCL", "1.0", (0.0, 0.0))]);
    s.wire("WIRES", (1.0, 2.0), (3.0, 2.0));
    let read = of(&[s]);
    let p = &read.pages[0].wires[0].points;
    assert!((p[1].0 - p[0].0 - 50.8).abs() < 0.011, "{p:?}");
}

#[test]
fn the_same_symbol_is_read_once() {
    let mut s = Sheet::new();
    s.device(("TAG1", "K1"), (50.0, 100.0), &[]);
    s.device(("TAG1", "K1"), (50.0, 150.0), &[]);
    assert_eq!(of(&[s]).definitions.len(), 1);
}

#[test]
fn files_without_a_drawing_are_refused() {
    assert!(read(vec![("a.wdp".into(), b"A.dwg".to_vec())], "x").is_err());
    assert!(read(vec![("a.dwg".into(), b"AC1032 broken".to_vec())], "x").is_err());
}
