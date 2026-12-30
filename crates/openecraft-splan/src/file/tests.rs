use super::*;

fn text(t: &str) -> Vec<u8> {
    let units: Vec<u16> = t.encode_utf16().collect();
    [(units.len() as i32).to_le_bytes().to_vec(), units.iter().flat_map(|u| u.to_le_bytes()).collect()].concat()
}

fn points(p: &[(f32, f32)]) -> Vec<u8> {
    p.iter().flat_map(|p| [p.0.to_le_bytes(), p.1.to_le_bytes()]).flatten().collect()
}

fn text_body(t: &str) -> Vec<u8> {
    let head = [vec![0, 0, 2], vec![0; 20]].concat();
    [head, points(&[(10.0, 20.0), (60.0, 20.0), (60.0, 45.0), (10.0, 45.0)]), text(t), vec![0; 4], b"\x05Arial".to_vec(), vec![0; 14], text(""), vec![0; 38]].concat()
}

fn line(p: &[(f32, f32)]) -> Vec<u8> {
    [vec![4, 0, 0, 2], vec![0; 20], (p.len() as i32 - 1).to_le_bytes().to_vec(), points(p), vec![0, 0, 0, 0, 0, 0, 1], vec![0; 14]].concat()
}

fn component(children: &[Vec<u8>]) -> Vec<u8> {
    let ids = [vec![0], 7i32.to_le_bytes().to_vec(), 3i32.to_le_bytes().to_vec(), vec![0]].concat();
    let extra = ["", "spare", "", ""].map(text).concat();
    [vec![7], (children.len() as i32 - 1).to_le_bytes().to_vec(), children.concat(), text_body("K?"), text("K1"), text_body("24V"), vec![0; 4], text("Relais"), text(""), vec![0; 17], extra, ids].concat()
}

fn sheet(name: &str, objects: &[Vec<u8>]) -> Vec<u8> {
    let size = [297i32.to_le_bytes(), 210i32.to_le_bytes()].concat();
    [text(name), size, vec![0; 16], (objects.len() as i32 - 1).to_le_bytes().to_vec(), objects.concat(), vec![255; 85], END_OF_SHEET.to_vec(), vec![0]].concat()
}

fn file(sheets: &[Vec<u8>]) -> Vec<u8> {
    [MAGIC.to_vec(), vec![0; 9], text(""), text(""), vec![0; 8], sheets.concat()].concat()
}

#[test]
fn all_sheets_are_read_with_their_components() {
    let page = [vec![3], text_body("Sheet <PAGENO>"), text("Sheet 2")].concat();
    let read = read(&file(&[sheet("Power", &[line(&[(0.0, 0.0), (5.0, 0.0)]), component(&[line(&[(1.0, 1.0), (2.0, 1.0)])])]), sheet("Control", &[page])])).unwrap();
    assert_eq!((read.sheets.len(), read.sheets_left, read.bytes_left, read.cut_off), (2, 0, 0, 0));
    let [wire, relay] = &read.sheets[0].objects[..] else { panic!() };
    assert_eq!((wire.kind, wire.arrow_start, wire.arrow_end), (Kind::Line, false, true));
    let c = relay.component.as_ref().unwrap();
    assert_eq!((c.designation.as_str(), c.value.as_str(), c.symbol.as_str(), c.id, c.parent), ("K1", "24V", "Relais", 7, 3));
    assert_eq!((relay.children.len(), c.extra[1].as_str()), (1, "spare"));
    let t = &read.sheets[1].objects[0];
    assert_eq!((t.text.as_str(), t.height, t.angle), ("Sheet 2", 25.0, 0.0));
}

#[test]
fn a_file_that_ends_early_keeps_what_it_has() {
    let bytes = file(&[sheet("A", &[line(&[(0.0, 0.0), (5.0, 0.0)]), line(&[(0.0, 9.0), (5.0, 9.0)])])]);
    let read = read(&bytes[..bytes.len() - 110]).unwrap();
    assert_eq!((read.sheets[0].objects.len(), read.cut_off), (1, 1));
}

#[test]
fn a_broken_file_is_an_error() {
    assert!(read(b"PK\x03\x04").is_err());
    assert!(read(MAGIC).is_err());
    let mut bytes = file(&[sheet("A", &[line(&[(0.0, 0.0), (5.0, 0.0)]), line(&[(0.0, 9.0), (5.0, 9.0)])])]);
    let first = bytes.windows(4).position(|w| w == [4, 0, 0, 2]).unwrap();
    bytes[first] = 99;
    assert!(read(&bytes).unwrap_err().contains("99"));
}
