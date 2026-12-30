use super::*;
use crate::epr::tests::{chunk, text, Rec};

fn file(prj: Vec<u8>) -> Vec<u8> {
    [SIGNATURES[1].to_vec(), prj].concat()
}

#[test]
fn chunks_are_read_as_a_tree() {
    let sheet = chunk("BLT", &Rec::new(8).i32(0, -5).u8(4, 7).0, &[text("TIT", "Blatt")]);
    let root = read(&file(chunk("PRJ", b"Haus\0", &[chunk("ANL", &[], &[sheet.clone(), sheet])]))).unwrap();
    assert!(root.is("PRJ") && root.string() == "Haus");
    let plant = root.child("ANL").unwrap();
    assert_eq!(plant.all("BLT").count(), 2);
    let sheet = plant.child("BLT").unwrap();
    assert_eq!((sheet.i32(0), sheet.u8(4), sheet.flag(4), sheet.flag(5)), (-5, 7, true, false));
    assert_eq!(sheet.child("TIT").unwrap().string(), "Blatt");
    // Fields behind the end of a record read as zero.
    assert_eq!((sheet.i32(6), sheet.id(100), sheet.text(100, 10)), (0, 0, String::new()));
    assert!(root.child("XYZ").is_none());
}

#[test]
fn texts_are_windows_1252() {
    let c = Chunk { data: vec![b'M', 0xFC, b'l', b'l', 0x80, 0, b'x', 0, 0xB2, 0], ..Default::default() };
    assert_eq!(c.string(), "Müll€");
    assert_eq!(c.text(0, 3), "Mül");
    assert_eq!(c.strings(), ["Müll€", "x", "²"]);
}

#[test]
fn a_long_payload_comes_in_parts() {
    // Two parts of a picture: 65 535 bytes and the rest, each with four bytes in front.
    let data: Vec<u8> = (0..70_000u32).map(|i| (i % 251) as u8).collect();
    let mut jpg = b"\x99JPG\xFF\xFF\x00\x00".to_vec();
    jpg.extend([1, 2, 0x71, 0x11]);
    jpg.extend(&data[..0xFFFF]);
    jpg.extend([0; 4]);
    let rest = &data[0xFFFF..];
    jpg.extend(b"\x99JPG");
    jpg.extend((rest.len() as u16).to_le_bytes());
    jpg.extend((!(rest.len() as u16)).to_le_bytes());
    jpg.extend([2, 2, 0x71, 0x11]);
    jpg.extend(rest);
    jpg.extend([0; 4]);
    jpg.extend(b"\x99END");
    let root = read(&file(chunk("PRJ", &[], &[chunk("BLD", &[], &[jpg]), text("TIT", "danach")]))).unwrap();
    assert_eq!(root.child("BLD").unwrap().child("JPG").unwrap().data, data);
    assert_eq!(root.child("TIT").unwrap().string(), "danach");
}

#[test]
fn damaged_files_are_refused() {
    let good = file(chunk("PRJ", b"Haus", &[text("TIT", "x")]));
    assert!(read(&good).is_ok());
    assert!(read(b"PK\x03\x04").is_err());
    assert!(read(&good[..good.len() - 1]).is_err());
    // The length and its complement do not agree.
    let mut bad = good.clone();
    bad[10] ^= 1;
    assert!(read(&bad).is_err());
    // Not the project chunk first.
    assert!(read(&file(text("TIT", "x"))).is_err());
    // Nested deeper than a file of the program is.
    let mut deep = text("TIT", "x");
    for _ in 0..20 {
        deep = chunk("ANL", &[], &[deep]);
    }
    assert!(read(&file(chunk("PRJ", &[], &[deep]))).is_err());
}
