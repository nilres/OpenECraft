use super::*;
use crate::analysis::{device, line, sheet, text};

fn file(sheets: Vec<Sheet>) -> File {
    File { sheets, ..Default::default() }
}

fn wire(a: Point, b: Point) -> Object {
    line(&[a, b])
}

#[test]
fn a_coil_and_its_contact_are_one_device() {
    let objects = vec![device("K1", "Schließer", 300.0, 500.0), device("K1", "Relais", 700.0, 500.0), wire((350.0, 500.0), (650.0, 500.0))];
    let s = source(&file(vec![sheet(objects)]), "Plan");
    let page = &s.pages[0];
    let functions: Vec<Function> = page.placements.iter().map(|p| s.definitions[&p.definition].function).collect();
    assert_eq!(functions, [Function::Contact(openecraft_core::symbols::ContactKind::No), Function::Coil]);
    assert!(s.definitions.values().flat_map(|d| &d.pins).all(|p| p.name.is_empty()), "a point named by its place would be one of both");
    assert_eq!(page.wires[0].points, [(35.0, 50.0), (65.0, 50.0)]);
}

#[test]
fn terminals_side_by_side_are_the_strip_named_beside_them() {
    let row = |y: f64| vec![device("1", "Klemme", 500.0, y), device("", "Klemme", 610.0, y), wire((500.0, y - 50.0), (500.0, y - 150.0)), wire((610.0, y - 50.0), (610.0, y - 150.0))];
    let named = [row(500.0), vec![text("X1", 350.0, 490.0)]].concat();
    let s = source(&file(vec![sheet(named), sheet(row(1500.0))]), "Plan");
    let strips: Vec<(&str, &[String])> = s.strips.iter().map(|(n, t)| (n.as_str(), &t.terminals[..])).collect();
    assert_eq!(strips, [("-X1", &["1".to_owned(), "2".into()][..]), ("-X?1", &["1".to_owned(), "2".into()][..])]);
    assert_eq!(s.pages[0].placements[1].source["import.added"], "terminal");
    assert_eq!(s.pages[1].placements[1].source["import.added"], "tag,terminal");
}

#[test]
fn a_wire_without_a_device_is_a_drawing_unless_its_names_lead_to_one() {
    let arrow = |y: f64, name: &str| [Object { arrow_end: true, ..wire((1000.0, y), (1200.0, y)) }, text(name, 1205.0, y - 12.0)];
    let first = [vec![device("K1", "", 950.0, 500.0)], arrow(500.0, "L1").to_vec()].concat();
    let second = [vec![device("K2", "", 300.0, 1500.0)], arrow(500.0, "L1").to_vec(), arrow(900.0, "L9").to_vec()].concat();
    let s = source(&file(vec![sheet(first), sheet(second)]), "Plan");
    let ends: Vec<&str> = s.pages[1].placements.iter().filter(|p| p.definition == END).map(|p| p.label.as_str()).collect();
    assert_eq!((ends, s.pages[1].wires.len()), (vec!["L1"], 1));
    assert_eq!((s.pages[1].texts[0].text.as_str(), s.pages[1].shapes.len()), ("L9", 1));
}

#[test]
fn a_sheet_without_a_component_is_a_drawing() {
    let s = source(&file(vec![sheet(vec![wire((100.0, 100.0), (900.0, 100.0)), text("Plan", 100.0, 200.0)])]), "Plan");
    let page = &s.pages[0];
    assert_eq!((page.kind.as_str(), page.wires.len(), page.shapes.len(), page.texts[0].size), (Some("Graphic"), 0, 1, 1.57));
    assert_eq!(s.losses[0].kind, LossKind::GraphicOnly);
}

#[test]
fn a_bitmap_is_drawn_as_png() {
    let mut bitmap = b"BM".to_vec();
    for v in [58u32, 0, 54, 40, 1, 1, 1 | 24 << 16, 0, 4, 0, 0, 0, 0] {
        bitmap.extend(v.to_le_bytes());
    }
    bitmap.extend([1, 2, 3, 0]);
    let image = |bitmap| Object { kind: Kind::Image, points: vec![(100.0, 100.0), (200.0, 100.0), (200.0, 300.0), (100.0, 300.0)], bitmap, ..Default::default() };
    let s = source(&file(vec![sheet(vec![image(bitmap), image(vec![1, 2])])]), "Plan");
    let [drawn] = &s.pages[0].images[..] else { panic!() };
    assert_eq!((drawn.a, drawn.b), ((10.0, 10.0), (20.0, 30.0)));
    assert!(drawn.data.starts_with("iVBOR"));
    assert!(s.losses.iter().any(|l| l.kind == LossKind::Missing && l.count == 1));
}
