use super::*;

/// A drawing in the groups of a DXF file: `0 LINE 8 0 10 5 …`.
pub(crate) fn dxf(blocks: &str, entities: &str) -> Vec<u8> {
    let groups = |s: &str| s.split('|').map(str::trim).filter(|s| !s.is_empty()).map(|g| {
        let (code, value) = g.split_once(' ').unwrap_or((g, ""));
        format!("{code}\n{value}\n")
    }).collect::<String>();
    format!("0\nSECTION\n2\nBLOCKS\n{}0\nENDSEC\n0\nSECTION\n2\nENTITIES\n{}0\nENDSEC\n0\nEOF\n", groups(blocks), groups(entities)).into_bytes()
}

pub(crate) fn line(a: (f32, f32), b: (f32, f32)) -> String {
    format!("0 LINE|8 0|10 {}|20 {}|11 {}|21 {}|", a.0, a.1, b.0, b.1)
}

pub(crate) fn rectangle(x: f32, y: f32, w: f32, h: f32) -> String {
    format!("0 LWPOLYLINE|8 0|90 4|70 1|10 {x}|20 {y}|10 {}|20 {y}|10 {}|20 {}|10 {x}|20 {}|", x + w, x + w, y + h, y + h)
}

pub(crate) fn attribute(tag: &str, text: &str, x: f32, y: f32) -> String {
    format!("0 ATTRIB|8 0|10 {x}|20 {y}|40 1.8|1 {text}|2 {tag}|70 0|")
}

/// A block of a connection point: a short line up from its place.
pub(crate) const PIN_BLOCK: &str = "0 BLOCK|2 Pin|10 0|20 0|0 LINE|8 0|10 0|20 0|11 0|21 4|0 CIRCLE|8 EPLAN_HIDDEN|10 0|20 0|40 0.5|0 ENDBLK|";

pub(crate) fn pin(name: &str, text: &str, x: f32, y: f32) -> String {
    format!("0 INSERT|66 1|2 Pin|8 0|10 {x}|20 {y}|{}{}0 SEQEND|", attribute("Connection_Name", name, x + 1.0, y), attribute("Connection_Description", text, x + 1.0, y))
}

#[test]
fn connection_points_come_from_the_attributes_of_their_blocks() {
    let d = Drawing::read(&dxf(PIN_BLOCK, &(rectangle(0.0, 0.0, 20.0, 30.0) + &pin("13", "DI1", 4.0, 0.0) + &pin("<Name>", "", 12.0, 0.0)))).unwrap();
    assert_eq!(d.pins, [Pin { at: p(4.0, 0.0), name: "13".into(), text: "DI1".into() }, Pin { at: p(12.0, 0.0), name: String::new(), text: String::new() }]);
    assert_eq!(d.placeholders, 1, "a placeholder is no designation");
    assert!(!d.geo.iter().any(|g| matches!(g.clone().plain(), Geo::Text { .. } | Geo::Circle(..))), "designations and the marks of the points are not drawn");
}

#[test]
fn numbered_points_of_one_block_lie_at_the_line_next_to_their_designation() {
    let block = "0 BLOCK|2 Two|10 0|20 0|0 LINE|8 0|10 0|20 0|11 0|21 10|0 LINE|8 0|10 8|20 0|11 8|21 10|0 ENDBLK|";
    let body = format!("0 INSERT|66 1|2 Two|8 0|10 100|20 50|{}{}{}0 SEQEND|", attribute("Connection_Name1", "A1", 101.0, 49.0), attribute("Connection_Name2", "A2", 109.0, 61.0), attribute("PLC_Address", "", 104.0, 55.0));
    let d = Drawing::read(&dxf(block, &body)).unwrap();
    assert_eq!(d.pins.iter().map(|q| (q.at, q.name.as_str())).collect::<Vec<_>>(), [(p(100.0, 50.0), "A1"), (p(108.0, 60.0), "A2")]);
    assert_eq!(d.fields, 1);
}

#[test]
fn a_text_hangs_from_the_point_its_alignment_says() {
    let text = |vertical: i32| format!("0 TEXT|8 0|10 0|20 0|40 4|1 X|72 1|73 {vertical}|11 10|21 20|");
    for (vertical, middle) in [(0, 22.0), (2, 20.0), (3, 18.0)] {
        let d = Drawing::read(&dxf("", &text(vertical))).unwrap();
        assert!(matches!(&d.geo[0], Geo::Text { pos, .. } if (pos.y - middle).abs() < 1e-3), "{vertical}");
    }
}

#[test]
fn the_front_view_of_a_sheet_is_the_part_of_the_size_of_the_device() {
    let sheet = rectangle(0.0, 0.0, 420.0, 297.0) + &rectangle(50.0, 100.0, 22.5, 90.0) + &rectangle(150.0, 100.0, 110.0, 90.0);
    let d = Drawing::read(&dxf("", &sheet)).unwrap();
    assert!(d.is_sheet());
    let front = |wanted| d.front(wanted).and_then(|f| f.model()).map(|m| (m.width, m.height));
    assert_eq!(front(Some((22.5, 90.0))), Some((22.5, 90.0)));
    assert_eq!(front(None), Some((110.0, 90.0)));
    assert_eq!(front(Some((45.0, 90.0))), None, "no view of that size");
}

#[test]
fn a_drawing_in_inches_is_read_in_millimetres() {
    let mut file = String::from("0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n1\n0\nENDSEC\n");
    file.push_str(&String::from_utf8(dxf("", &line((0.0, 0.0), (1.0, 2.0)))).unwrap());
    assert_eq!(Drawing::read(file.as_bytes()).unwrap().bounds().map(size), Some((25.4, 50.8)));
}

#[test]
fn blocks_that_multiply_are_refused() {
    let mut blocks = String::from("0 BLOCK|2 B0|10 0|20 0|0 LINE|10 0|20 0|11 1|21 1|0 ENDBLK|");
    for k in 1..8 {
        blocks += &format!("0 BLOCK|2 B{k}|10 0|20 0|{}0 ENDBLK|", format!("0 INSERT|2 B{}|10 0|20 0|", k - 1).repeat(20));
    }
    assert!(Drawing::read(&dxf(&blocks, "0 INSERT|2 B7|10 0|20 0|")).is_err());
}
