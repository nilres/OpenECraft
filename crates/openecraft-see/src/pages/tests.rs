use super::*;
use crate::drawing::{Pen, Section};
use serde_json::{json, Value};

pub fn row(v: Value) -> Row {
    v.as_object().cloned().unwrap_or_default()
}

pub fn object(key: u32, component: u16, kind: Kind, children: Vec<Rc<Object>>) -> Rc<Object> {
    Rc::new(Object { key: Some(key), layer: 1, scale: 1.0, component, kind, children })
}

pub fn letters(key: u32, text: &str, at: [f64; 2]) -> Rc<Object> {
    object(key, 0, Kind::Text(Box::new(Text { text: text.into(), at, height: 2.5, ..Default::default() })), Vec::new())
}

pub fn pin(key: u32, counter: u32, at: [f64; 2]) -> Rc<Object> {
    object(key, 0, Kind::Connection { at, counter, name: String::new() }, Vec::new())
}

pub fn symbol(key: u32, component: u16, children: Vec<Rc<Object>>) -> Rc<Object> {
    object(key, component, Kind::Symbol { name: "S".into(), at: [0.0, 0.0] }, children)
}

pub fn wire(points: [[f64; 2]; 2]) -> Rc<Object> {
    object(WIRES[0], 0, Kind::Line { pen: Pen::default(), points }, Vec::new())
}

/// A motor (1) at a location, a terminal (2) and a cable (3) with one core.
pub fn tables() -> Tables {
    let component = |n: i64, name: &str, higher: &str, lower: &str| (n, row(json!({ "Counter": n, "Name": name, "HigherName": higher, "LowerName": lower, "DeviceLocationCounter": 1 })));
    let connection = |n: i64, of: i64, kind: i64, number: i64, name: &str| (n, row(json!({ "Counter": n, "CompCounter": of, "ObjectType": kind, "ConnectionNumber": number, "ConnectionText": name, "PageCounter": 1 })));
    Tables {
        contents: Vec::new(),
        components: [component(1, "M1", "", ""), component(2, "X1:4", "X1", "4"), component(3, "W1", "", "")].into(),
        connections: [connection(10, 1, 18_000, 0, "U"), connection(11, 1, 18_000, 1, ""), connection(12, 2, 16_000, 0, "1"), connection(20, 3, 19_500, 0, "BK"), connection(21, 3, 19_500, 1, "BK")].into(),
        targets: Vec::new(),
        locations: [(1, row(json!({ "Counter": 1, "Device": "=A1", "Location": "+S1" })))].into(),
        drawing_types: HashMap::new(),
        object_names: HashMap::new(),
        signals: Vec::new(),
        types: Vec::new(),
        suppliers: HashMap::new(),
        goods_groups: HashMap::new(),
        type_properties: Vec::new(),
        assemblies: Vec::new(),
        project_texts: BTreeMap::new(),
        text_ids: [40].into(),
        page_texts: HashMap::new(),
        component_texts: [(1, [(i64::from(DESCRIPTION), "Pump".to_owned())].into())].into(),
        connection_texts: HashMap::new(),
        unread: Vec::new(),
    }
}

fn page(kind: i64, objects: Vec<Rc<Object>>) -> Pages {
    page_of(&tables(), kind, objects)
}

pub fn page_of(t: &Tables, kind: i64, objects: Vec<Rc<Object>>) -> Pages {
    let mut all = Pages::default();
    let drawing = Drawing { schema: 0x20, objects, settings: vec![(SETTING_HEIGHT, drawing::Value::Number(300.0)), (SETTING_WIDTH, drawing::Value::Number(400.0)), (SETTING_SCALE, drawing::Value::Number(10.0))], sections: vec![Section { rect: [10.0, 20.0, 390.0, 290.0], columns: vec!["0".into(), "1".into()], ..Default::default() }] };
    Sheet::read(&mut all, t, &row(json!({ "Counter": 1, "Page": "7", "DrawingType": kind, "DeviceLocationCounter": 1 })), &drawing);
    all
}

#[test]
fn a_symbol_is_placed_at_its_first_connection_point() {
    let all = page(1000, vec![symbol(18_000, 1, vec![pin(2, 11, [100.0, 190.0]), pin(1, 10, [100.0, 200.0]), letters(TAG, "M1", [90.0, 195.0]), letters(160_031, "note", [90.0, 180.0])]), wire([[100.0, 200.0], [100.0, 250.0]])]);
    let page = &all.out.pages[0];
    assert_eq!(page.full_name(), "=A1+S1&1000/7");
    let p = &page.placements[0];
    assert_eq!((p.at, p.tag.as_str(), p.main), ((100.0, 100.0), "=A1+S1-M1", Some(true)));
    // The source has no name for the second: its number, in the symbol only.
    assert_eq!((&p.pin_names[..], &p.replaced_pin_names[..]), (&["U".to_owned(), "2".to_owned()][..], &[1][..]));
    // It does not show the description at the symbol.
    assert_eq!((p.function_text.as_str(), &p.source["import.description"]), ("", &json!("Pump")));
    assert_eq!(all.out.definitions[&p.definition].pins[1].at, (0.0, 10.0));
    assert_eq!(page.wires[0].points, [(100.0, 100.0), (100.0, 50.0)]);
    assert_eq!(all.places[&all.nodes[&11]].1, (100.0, 110.0));
}

#[test]
fn a_terminal_has_the_tag_of_its_strip() {
    let all = page(1000, vec![symbol(16_000, 2, vec![pin(1, 12, [50.0, 50.0]), pin(2, 0, [50.0, 50.0])])]);
    let p = &all.out.pages[0].placements[0];
    assert_eq!((p.tag.as_str(), p.label.as_str()), ("=A1+S1-X1", "4"));
    assert_eq!(all.out.definitions[&p.definition].bridges, [(0, 1)]);
    assert_eq!(all.report[0].1, "connection point drawn without one in the tables");
}

#[test]
fn a_core_is_a_piece_of_wire() {
    let all = page(1000, vec![symbol(CABLE, 3, vec![pin(1, 20, [60.0, 100.0]), pin(2, 21, [60.0, 90.0])])]);
    let w = &all.out.pages[0].wires[0];
    assert_eq!((w.cable.as_str(), w.core.as_str(), &w.points[..]), ("=A1+S1-W1", "BK", &[(60.0, 200.0), (60.0, 210.0)][..]));
    assert_eq!(all.cables[0].cores["BK"], [20, 21]);
    assert!(all.out.pages[0].placements.is_empty());
}

#[test]
fn the_texts_of_a_frame_are_placeholders() {
    let all = page(1000, vec![symbol(FRAME, 0, vec![letters(40, "Smith", [10.0, 10.0]), letters(41, "Drawn by", [5.0, 10.0])])]);
    let (page, frame) = (&all.out.pages[0], &all.out.frames["SEE 1000"]);
    assert_eq!((page.drawn_frame.as_str(), &page.source["40"]), ("SEE 1000", &json!("Smith")));
    assert_eq!(frame.texts.iter().map(|t| t.text.as_str()).collect::<Vec<_>>(), ["{prop:import.40}", "Drawn by"]);
    assert_eq!(frame.grid.as_ref().map(|g| (g.a, g.b)), Some(((10.0, 10.0), (390.0, 280.0))));
}

#[test]
fn a_mounting_plate_has_its_real_size() {
    let outline = |a: [f64; 2], b: [f64; 2]| object(0, 0, Kind::Line { pen: Pen::default(), points: [a, b] }, Vec::new());
    let all = page(LAYOUT, vec![symbol(19_100, 0, vec![outline([100.0, 100.0], [160.0, 180.0])]), symbol(19_101, 0, vec![outline([110.0, 110.0], [113.5, 170.0])]), symbol(18_000, 1, vec![outline([300.0, 100.0], [310.0, 110.0])])]);
    let e = &all.out.enclosures[0];
    assert_eq!((e.width, e.height, e.parts.len()), (600.0, 800.0, 1));
    let rail = &e.parts[0];
    assert_eq!((rail.kind.as_str(), rail.at, rail.width, rail.height, rail.rotation), ("Rail", (100.0, 100.0), 600.0, 35.0, 90));
}

#[test]
fn names_are_sorted_by_their_numbers() {
    let mut names = ["X10", "X2", "PE", "1"];
    names.sort_by_key(|n| natural(n));
    assert_eq!(names, ["1", "PE", "X2", "X10"]);
}

#[test]
fn a_path_among_the_project_data_keeps_the_name_of_its_file() {
    assert_eq!(without_folder(r"C:\Users\smith\Plant 1.sep"), "Plant 1.sep");
    assert_eq!(without_folder(r"\\server\share\Plant 1.sep"), "Plant 1.sep");
    assert_eq!([r"Line 1\2", "C: open"].map(without_folder), [r"Line 1\2", "C: open"]);
}
