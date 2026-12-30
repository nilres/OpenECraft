use crate::source::source;
use openecraft_base::zip::ZipWriter;
use openecraft_core::model::Project;
use openecraft_core::netlist::Netlist;
use openecraft_import::model::{Graphic, Source};
use std::io::Write;

const E: &str = "electric";
const P: &str = "pneumatic";

/// A circuit of artificial parts. Every part is centred at its place.
#[derive(Default)]
struct File {
    symbols: String,
    objects: String,
    layers: &'static str,
}

impl File {
    /// `pins`: name, kind and place from the middle of the part. `inner`: further content of the object.
    fn part(&mut self, id: &str, reference: &str, tag: &str, at: (i32, i32), pins: &[(&str, &str, i32, i32)], inner: &str) {
        let pins: String = pins.iter().map(|(n, kind, x, y)| format!(r#"<connector ident="{n}" designation="{n}" cx="{x}" cy="{y}" type="{kind}"/>"#)).collect();
        self.symbols += &format!(r#"<symbol ident="s{id}"><symbol-layer ident="b" ref-x="0" ref-y="0"><rect x1="-10" y1="-10" width="20" height="20"/>{pins}</symbol-layer>{}</symbol>"#, self.layers);
        let (x, y) = (at.0 - 10, at.1 - 10);
        self.objects += &format!(r#"<component ident="{id}" x1="{x}" y1="{y}" width="20" height="20" object-ref="{reference}" symbol-ref="s{id}"><dki-data><designation value="{tag}"/></dki-data>{inner}</component>"#);
    }

    fn resistor(&mut self, id: &str, tag: &str, at: (i32, i32)) {
        self.part(id, "ET.Passive.Resistor", tag, at, &[("1", E, 0, -20), ("2", E, 0, 20)], "");
    }

    /// `points` from the start of the line.
    fn line(&mut self, from: &str, to: &str, points: &str) {
        self.objects += &format!(r#"<connect ident="c{from}{to}" con1="{from}" con2="{to}" points="{points}"/>"#);
    }

    fn xml(&self) -> Vec<u8> {
        let (s, o) = (&self.symbols, &self.objects);
        format!(r#"<?xml version="1.0"?><fluidtools2 creator="FluidSIM" version="5"><section type="symbol-graphics">{s}</section><section type="circuit-objects">{o}</section></fluidtools2>"#).into_bytes()
    }

    fn read(&self) -> Source {
        source(&self.xml(), "Test").unwrap()
    }
}

fn project(s: &Source) -> Project {
    openecraft_import::output::project(s).unwrap().0
}

/// The nets with two points or more, as `tag:pin`.
fn nets(p: &Project) -> Vec<Vec<String>> {
    let mut out: Vec<Vec<String>> = Netlist::build(p, true).nets.iter().map(|n| {
        let mut pins: Vec<String> = n.pins.iter().map(|q| (&p.pages[q.page].symbols[q.sym], q.pin)).filter(|(s, _)| !s.tag.is_empty()).map(|(s, i)| {
            let own = p.symbols.iter().find(|d| d.key == s.sym).map(|d| d.pins[i].label.to_string());
            format!("{}:{}", s.tag, s.pins.get(i).filter(|n| !n.is_empty()).cloned().or(own).unwrap_or_default())
        }).collect();
        pins.sort();
        pins.dedup();
        pins
    }).filter(|n| n.len() > 1).collect();
    out.sort();
    out
}

fn found(s: &Source, text: &str) -> usize {
    s.losses.iter().filter(|l| l.text.starts_with(text)).map(|l| l.count).sum()
}

fn two_resistors() -> File {
    let mut f = File::default();
    f.resistor("A", "-R1", (100, 100));
    f.resistor("B", "-R2", (200, 100));
    f
}

#[test]
fn a_line_joins_the_points_at_its_ends() {
    let mut f = two_resistors();
    f.line("A.b.2", "B.b.1", "0,0 50,0 50,-40 100,-40");
    let s = f.read();
    assert_eq!(nets(&project(&s)), [["-R1:2", "-R2:1"]]);
    assert_eq!(s.pages[0].wires.len(), 1);
    assert_eq!(s.format, "fluidsim");
}

#[test]
fn a_packed_file_reads_the_same_and_other_files_are_refused() {
    let mut f = two_resistors();
    f.line("A.b.2", "B.b.2", "0,0 100,0");
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    gz.write_all(&f.xml()).unwrap();
    assert_eq!(nets(&project(&source(&gz.finish().unwrap(), "Test").unwrap())), [["-R1:2", "-R2:2"]]);
    assert!(source(b"no circuit", "Test").is_err());
    assert!(source(b"<other/>", "Test").is_err());
}

#[test]
fn old_files_have_the_points_of_drawings_as_hexadecimal_doubles() {
    let hex: String = [1.0, 2.5, 3.0, -4.0].iter().flat_map(|v: &f64| v.to_le_bytes()).map(|b| format!("{b:02x}")).collect();
    let root = crate::file::read(format!("<fluidtools><polyline>{hex}</polyline><line>{hex}</line></fluidtools>").as_bytes()).unwrap();
    assert_eq!(root.children[0].attr("points"), Some("1,3 2.5,-4"));
    let line = &root.children[1];
    assert_eq!([line.attr("x1"), line.attr("y1"), line.attr("x2"), line.attr("y2")], [Some("1"), Some("3"), Some("2.5"), Some("-4")]);
}

#[test]
fn an_end_without_a_point_is_reported_and_joins_nothing() {
    let mut f = two_resistors();
    f.line("A.b.2", "X.b.1", "0,0 100,0");
    let s = f.read();
    assert_eq!(found(&s, "line with an end at no connection point"), 1);
    assert!(nets(&project(&s)).is_empty());
}

#[test]
fn a_way_that_cannot_be_read_is_drawn_straight() {
    let mut f = two_resistors();
    f.line("A.b.2", "B.b.2", "0,0 x,y 3,4");
    let s = f.read();
    assert_eq!(found(&s, "way of a line that cannot be read"), 1);
    assert_eq!(nets(&project(&s)), [["-R1:2", "-R2:2"]]);
}

#[test]
fn a_bend_on_a_point_of_another_net_does_not_join() {
    let mut f = two_resistors();
    f.resistor("C", "-R3", (150, 140));
    // The bend lies on the upper point of -R3.
    f.line("A.b.2", "B.b.2", "0,0 50,0 100,0");
    let mut other = File::default();
    other.resistor("D", "-R4", (300, 100));
    f.symbols += &other.symbols;
    f.objects += &other.objects;
    f.line("C.b.2", "D.b.2", "0,0 150,0 150,-40");
    let s = f.read();
    let moved = found(&s, "bend on a point of another net");
    let told = found(&s, "line on a point of another net");
    assert!(moved + told > 0);
    let nets = nets(&project(&s));
    assert!(nets.contains(&vec!["-R3:2".into(), "-R4:2".into()]));
    assert!(told > 0 || nets.contains(&vec!["-R1:2".into(), "-R2:2".into()]));
}

#[test]
fn points_on_each_other_are_joined_and_reported_if_of_different_kinds() {
    let mut f = File::default();
    f.part("A", "Pneu.X", "-A1", (100, 100), &[("1", P, 0, 20)], "");
    f.part("B", "Pneu.Y", "-A2", (100, 140), &[("1", P, 0, -20)], "");
    let s = f.read();
    assert_eq!(nets(&project(&s)), [["-A1:1", "-A2:1"]]);
    // The project joins all points of a place.
    f.resistor("C", "-R1", (100, 140));
    let s = f.read();
    assert_eq!(found(&s, "points of different kinds on each other"), 1);
}

#[test]
fn a_part_with_both_kinds_of_points_becomes_two_symbols_of_one_tag() {
    let mut f = File::default();
    f.part("A", "ET.Sensor.PressureSwitch", "-BP1", (100, 100), &[("X", P, -20, 0), ("13", E, 0, -20), ("14", E, 0, 20)], "");
    let s = f.read();
    let tags: Vec<&str> = s.pages[0].placements.iter().map(|p| p.tag.as_str()).collect();
    assert_eq!(tags, ["-BP1", "-BP1"]);
    assert_eq!(found(&s, "part with fluid and electrical points"), 1);
}

#[test]
fn terminals_without_a_number_get_one_each() {
    let mut f = two_resistors();
    for (id, x) in [("T1", 300), ("T2", 340)] {
        f.symbols += &format!(r#"<symbol ident="s{id}"><symbol-layer ident="b"><connector ident="1" cx="0" cy="-12" type="electric"/><connector ident="2" cx="0" cy="12" type="electric"/></symbol-layer></symbol>"#);
        f.objects += &format!(r#"<terminal ident="{id}" x1="{x}" y1="100" width="8" height="8" symbol-ref="s{id}"><terminal-data/></terminal>"#);
    }
    let s = f.read();
    let mut labels: Vec<(&str, &str)> = s.pages[0].placements.iter().filter(|p| p.tag.starts_with("-X")).map(|p| (p.tag.as_str(), p.label.as_str())).collect();
    labels.dedup();
    assert_eq!(labels.len(), 2);
    assert!(labels.iter().all(|l| l.0 == "-X" && !l.1.is_empty()));
    assert_eq!((found(&s, "terminal strip -X added"), found(&s, "terminal number added")), (2, 2));
}

#[test]
fn a_potential_shows_its_own_value() {
    let mut f = File::default();
    f.part("A", "ET.Source.Pot24V", "", (100, 100), &[("+", E, 0, 8)], r#"<const ident="pot" value="5" unit="V"/>"#);
    let s = f.read();
    let texts: Vec<&str> = s.definitions.values().flat_map(|d| &d.graphics).filter_map(|g| match g {
        Graphic::Text { text, .. } => Some(text.as_str()),
        _ => None,
    }).collect();
    assert_eq!(texts.len(), 1);
    assert_eq!(texts[0].replace(' ', ""), "5V");
}

#[test]
fn a_text_that_shows_something_of_a_part_or_the_title_block_is_not_a_text_of_the_sheet() {
    let mut f = two_resistors();
    let text = |id: &str, more: &str, value: &str| format!(r#"<text-box ident="{id}" x1="10" y1="10" width="50" height="14" value="{value}" {more}/>"#);
    f.objects += &text("t1", r#"is-link="true" link-refs="1""#, "10 k");
    f.objects += &text("t2", r#"layer-ref="0""#, "Drawn by");
    f.objects += &text("t3", r#"layer-ref="1""#, "Press");
    f.part("C", "ET.Passive.Fuse", "-F1", (300, 100), &[("1", E, 0, -20), ("2", E, 0, 20)], r#"<user-data><attribute name="R" value="10 k" display-ref="t1"/></user-data>"#);
    let xml = String::from_utf8(f.xml()).unwrap().replacen("<section", r#"<section type="drawing-layers"><drawing-layer ident="0" name="~LabelDrawingFrame"/></section><section"#, 1);
    let s = source(xml.as_bytes(), "Test").unwrap();
    let texts: Vec<&str> = s.pages[0].texts.iter().map(|t| t.text.as_str()).collect();
    assert_eq!(texts, ["Press"]);
    assert_eq!(found(&s, "text in the frame or the title block"), 1);
}

#[test]
fn a_valve_whose_positions_cannot_be_read_is_reported() {
    let mut f = File { layers: r#"<symbol-layer ident="B1_1" ref-x="0" ref-y="0"><rect x1="0" y1="-12" width="36" height="24"/><line x1="9" y1="bad" x2="9" y2="12"/></symbol-layer><symbol-layer ident="CON1"><connector ident="2" cx="9" cy="-16" type="pneumatic"/></symbol-layer>"#, ..File::default() };
    f.part("V", "Pneu.DirectionalValve.V", "-QM1", (100, 100), &[("1", P, 0, 20)], r#"<classification-data><type value="valve"/></classification-data>"#);
    assert_eq!(found(&f.read(), "positions of a directional valve that cannot be read"), 1);
}

/// Steps, transitions and actions, each with all points it can have.
fn chart(parts: &[(&str, &str, &str)], lines: &[(&str, &str)]) -> Source {
    let mut f = File::default();
    for (i, (id, kind, values)) in parts.iter().enumerate() {
        let names: &[&str] = match *kind {
            "Step" => &["GC_S_in", "GC_S_out", "GC_S_A"],
            "Transition" => &["GC_T_in", "GC_T_out", "GC_T_A"],
            "Action" => &["GC_A_S1", "GC_A_S2"],
            _ => &["1", "2", "3"],
        };
        let pins: Vec<(&str, &str, i32, i32)> = names.iter().enumerate().map(|(n, name)| (*name, "grafcet", n as i32 * 8 - 8, 10)).collect();
        let values: String = values.split('|').filter_map(|v| v.split_once('=')).map(|(k, v)| format!(r#"<const ident="{k}" value="{v}"/>"#)).collect();
        f.part(id, &format!("Grafcet.{kind}"), "", (100 + i as i32 * 60, 100), &pins, &values);
    }
    for (a, b) in lines {
        let path = |p: &str| p.replace('.', ".b.");
        f.line(&path(a), &path(b), "0,0 10,10");
    }
    f.read()
}

fn of<'a>(s: &'a Source, list: &str, id: &str) -> &'a serde_json::Value {
    s.raw["fluidsim.grafcet"][list].as_array().unwrap().iter().find(|t| t["id"] == id).unwrap()
}

#[test]
fn a_chart_keeps_what_its_transitions_join() {
    let s = chart(
        &[("S0", "Step", "name=0|flags=initial"), ("S1", "Step", "name=1"), ("S2", "Step", "name=2"), ("T1", "Transition", "condition=RE -SF1.signal*-BG1"), ("T2", "Transition", "condition=c"), ("D", "SyncRule", ""), ("M", "MultiPin", "")],
        &[("S0.GC_S_out", "T1.GC_T_in"), ("T1.GC_T_out", "D.1"), ("D.2", "S1.GC_S_in"), ("D.3", "S2.GC_S_in"), ("S1.GC_S_out", "M.1"), ("S2.GC_S_out", "M.2"), ("M.3", "T2.GC_T_in"), ("T2.GC_T_out", "S0.GC_S_in")],
    );
    let (one, two) = (of(&s, "transitions", "T1"), of(&s, "transitions", "T2"));
    assert_eq!(one["from"], serde_json::json!(["0"]));
    assert_eq!(one["to"], serde_json::json!(["1", "2"]));
    assert_eq!(one["receptivity"], "⬆-SF1 · -BG1");
    assert_eq!(two["from"], serde_json::json!(["1", "2"]));
    assert_eq!(s.raw["fluidsim.grafcet"]["steps"][0]["initial"], true);
    // Only the second branch has no double line.
    assert_eq!(found(&s, "GRAFCET: several steps at a transition without a double line"), 1);
}

#[test]
fn a_chart_keeps_its_actions() {
    let s = chart(
        &[("S1", "Step", "name=1"), ("T1", "Transition", "condition=x|target-info=9"), ("A1", "Action", "actionType=0|var=-MB1"), ("A2", "Action", "actionType=5|var=C|allocation=C+1|condition=[C &gt; 2]"), ("A3", "Action", "actionType=4|var=J")],
        &[("S1.GC_S_A", "A1.GC_A_S1"), ("A1.GC_A_S2", "A2.GC_A_S1"), ("A3.GC_A_S1", "T1.GC_T_A")],
    );
    let action = |id| of(&s, "actions", id);
    assert_eq!((&action("A1")["step"], &action("A1")["kind"], &action("A1")["text"]), (&"1".into(), &"continuous".into(), &"-MB1".into()));
    assert_eq!((&action("A2")["step"], &action("A2")["condition"], &action("A2")["text"]), (&"1".into(), &"⬆(C > 2)".into(), &"C := C+1".into()));
    assert_eq!((&action("A3")["transition"], &action("A3")["text"]), (&"T1".into(), &"J := 1".into()));
    assert_eq!(found(&s, "GRAFCET: jumps to a step that does not exist"), 1);
    assert_eq!(found(&s, "GRAFCET: transitions without a step before"), 1);
}

fn archive(files: &[(&str, &File)]) -> Source {
    let mut zip = ZipWriter::new("2026-01-01");
    files.iter().for_each(|(name, f)| zip.add(name, &f.xml()));
    source(&zip.finish(), "Test").unwrap()
}

#[test]
fn circuits_of_one_archive_join_nothing_by_equal_tags() {
    let mut a = two_resistors();
    a.line("A.b.2", "B.b.1", "0,0 50,0 50,-40 100,-40");
    let mut b = File::default();
    b.resistor("A", "-R1", (100, 100));
    b.resistor("B", "-R7", (200, 100));
    b.line("A.b.2", "B.b.2", "0,0 100,0");
    let s = archive(&[("set/c10.circ", &b), ("set/c2.circ", &a), ("set/read me.txt", &a)]);
    assert_eq!(s.pages.len(), 2);
    assert_eq!(found(&s, "device in several circuits"), 1);
    let tags: Vec<&str> = s.pages.iter().flat_map(|p| &p.placements).map(|p| p.tag.as_str()).collect();
    // c2 comes before c10; -R1 is in both and is kept apart.
    assert_eq!((tags[1], tags[3]), ("-R2", "-R7"));
    assert!(tags[0] != tags[2] && tags[0].ends_with("-R1") && tags[2].ends_with("-R1"));
    assert_eq!(nets(&project(&s)).len(), 2);
}

#[test]
fn a_circuit_of_an_archive_that_cannot_be_read_is_named() {
    let mut zip = ZipWriter::new("2026-01-01");
    zip.add("a.circ", &two_resistors().xml());
    zip.add("b.circ", b"broken");
    let s = source(&zip.finish(), "Test").unwrap();
    assert_eq!(s.pages.len(), 1);
    assert!(s.losses.iter().any(|l| l.text.starts_with("circuit that cannot be read") && l.place.starts_with("b.circ")));
}
