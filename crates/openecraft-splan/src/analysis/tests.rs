use super::*;
use crate::file;

pub(crate) fn line(points: &[Point]) -> Object {
    Object { kind: Kind::Line, points: points.to_vec(), width: 2, ..Default::default() }
}

pub(crate) fn text(t: &str, x: f64, y: f64) -> Object {
    let w = 18.0 * t.len() as f64;
    Object { kind: Kind::Text, points: vec![(x, y), (x + w, y), (x + w, y + 25.0), (x, y + 25.0)], text: t.into(), height: 25.0, ..Default::default() }
}

pub(crate) fn device(designation: &str, symbol: &str, x: f64, y: f64) -> Object {
    let (a, b) = ((x - 50.0, y - 50.0), (x + 50.0, y + 50.0));
    let body = Object { kind: Kind::Rectangle, points: vec![a, (b.0, a.1), b, (a.0, b.1), a], ..Default::default() };
    let component = file::Component { designation: designation.into(), symbol: symbol.into(), ..Default::default() };
    Object { kind: Kind::Component, children: vec![body], component: Some(Box::new(component)), ..Default::default() }
}

pub(crate) fn sheet(objects: Vec<Object>) -> Sheet {
    Sheet { name: "Sheet".into(), width: 297.0, height: 210.0, objects }
}

/// The devices each net joins, with the names of the net.
fn nets(sheet: &Sheet) -> Vec<String> {
    let c = analyze(sheet, 1, None);
    let mut nets: Vec<String> = c
        .nets
        .iter()
        .map(|n| {
            let mut all: Vec<String> = n.pins.iter().map(|&(i, _)| c.components[i].designation.clone()).chain(n.ends.iter().map(|e| e.name.clone())).collect();
            all.sort();
            all.join(" ")
        })
        .collect();
    nets.sort();
    nets
}

#[test]
fn wires_join_at_their_ends_and_solder_points_only() {
    let mut objects = vec![device("K1", "", 200.0, 500.0), device("K2", "", 800.0, 500.0), device("K3", "", 500.0, 200.0), device("K4", "", 500.0, 800.0)];
    objects.extend([line(&[(250.0, 500.0), (750.0, 500.0)]), line(&[(500.0, 250.0), (500.0, 750.0)])]);
    assert_eq!(nets(&sheet(objects.clone())), ["K1 K2", "K3 K4"]);
    let dot = Object { kind: Kind::Dot, points: vec![(500.0, 500.0)], ..Default::default() };
    assert_eq!(nets(&sheet([objects.clone(), vec![dot]].concat())), ["K1 K2 K3 K4"]);
    objects[5] = line(&[(500.0, 250.0), (500.0, 505.0)]);
    assert_eq!(nets(&sheet(objects)), ["K1 K2 K3"], "drawn a little over the line");
}

#[test]
fn a_wire_that_turns_back_touches_the_device_there() {
    let objects = vec![device("K1", "", 200.0, 500.0), device("K2", "", 500.0, 200.0), line(&[(250.0, 500.0), (500.0, 500.0), (500.0, 250.0), (500.0, 600.0)])];
    assert_eq!(nets(&sheet(objects)), ["K1 K2"]);
}

#[test]
fn only_a_text_at_an_arrow_is_a_name() {
    let arrow = Object { arrow_end: true, ..line(&[(250.0, 500.0), (400.0, 500.0)]) };
    let objects = vec![device("K1", "", 200.0, 500.0), arrow.clone(), text("L1", 405.0, 488.0), line(&[(250.0, 520.0), (400.0, 520.0)]), text("L2", 405.0, 512.0)];
    assert_eq!(nets(&sheet(objects)), ["K1", "K1 L1"]);
    let at_device = vec![device("K1", "", 200.0, 500.0), device("K2", "", 450.0, 500.0), arrow, text("L1", 330.0, 470.0)];
    assert_eq!(nets(&sheet(at_device)), ["K1 K2"], "it shows a direction");
}

#[test]
fn a_collecting_line_joins_wires_of_one_number() {
    let mut objects = vec![Object { width: 4, ..line(&[(1000.0, 300.0), (1000.0, 700.0)]) }];
    for (k, number) in ["1", "2"].iter().enumerate() {
        let (y, z) = (350.0 + 200.0 * k as f64, 450.0 + 200.0 * k as f64);
        objects.extend([device(&format!("A{number}"), "", 700.0, y), device(&format!("B{number}"), "", 1300.0, z)]);
        objects.extend([line(&[(1000.0, y), (750.0, y)]), line(&[(1000.0, z), (1250.0, z)]), text(number, 940.0, y - 32.0), text(number, 1040.0, z - 32.0)]);
    }
    assert_eq!(nets(&sheet(objects.clone())), ["A1 B1.1:1", "A2 B1.1:2", "B1 B1.1:1", "B1.1:2 B2"]);
    objects.retain(|o| o.kind != Kind::Text);
    assert_eq!(nets(&sheet(objects)), ["A1 A2 B1 B2"], "without numbers it is a wire");
}

#[test]
fn connection_points_have_the_name_drawn_beside_them() {
    let mut relay = device("K1", "Relais", 500.0, 500.0);
    relay.children.push(Object { kind: Kind::Contact, ..text("A1", 490.0, 420.0) });
    relay.children.push(text("PE I L N", 440.0, 560.0));
    let wires = [(500.0, 450.0), (455.0, 550.0), (520.0, 550.0), (550.0, 500.0)].map(|p| line(&[p, (p.0, if p.1 < 500.0 { 100.0 } else { 900.0 })]));
    let page = sheet([vec![relay], wires.to_vec()].concat());
    let content = analyze(&page, 1, None);
    let names: Vec<&str> = content.components[0].pins.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["A1", "PE", "L", "N"]);
}

#[test]
fn a_terminal_has_one_point_on_each_side_of_a_level() {
    let wires = |xs: &[f64]| xs.iter().flat_map(|&x| [line(&[(x, 450.0), (x, 100.0)]), line(&[(x, 550.0), (x, 900.0)])]).collect::<Vec<_>>();
    for (symbol, expected) in [("Klemme", vec!["1", "2"]), ("Klemmen", vec!["1.1", "1.2", "2.1", "2.2"])] {
        let page = sheet([vec![device("1", symbol, 500.0, 500.0)], wires(&[480.0, 520.0])].concat());
        let names: Vec<String> = analyze(&page, 1, None).components[0].pins.iter().map(|p| p.name.clone()).collect();
        assert_eq!(names, expected);
    }
}

#[test]
fn a_frame_keeps_its_title_block_out_of_the_content() {
    let border = |a: Point, b: Point| Object { kind: Kind::Rectangle, points: vec![a, (b.0, a.1), b, (a.0, b.1), a], ..Default::default() };
    let objects = [border((25.0, 25.0), (2945.0, 2075.0)), line(&[(25.0, 75.0), (2945.0, 75.0)]), border((2000.0, 1900.0), (2945.0, 2075.0)), text("Title", 2100.0, 1950.0), text("Motor", 1000.0, 1000.0)];
    let frame = Frame::of(&objects).unwrap();
    assert_eq!(objects.iter().map(|o| frame.holds(o)).collect::<Vec<_>>(), [true, true, true, true, false]);
    assert!(Frame::of(&objects[4..]).is_none());
}
