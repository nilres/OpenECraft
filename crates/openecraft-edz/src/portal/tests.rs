use super::*;
use crate::drawing::{attribute, dxf, line, pin, rectangle, PIN_BLOCK};
use crate::zipped::{read, Format};
use openecraft_core::symlib::ema;
use openecraft_core::zip::ZipWriter;

const COMMERCIAL: &str = "#comment\r\nPart number,Manufacturer (abbreviation),Manufacturer (full name),Type number,Order number,Product group,Description 1,Description 2,Long description,Weight,Link to external document 1\r\nMAK.100-1,MAK,Maker Ltd,T1,100-1,PLC,\"Module, 2 inputs\",Second,Second,0.1 kg,https://example.com/100-1\r\n";

fn archive(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = ZipWriter::new("2026-01-01T00:00:00Z");
    for (name, data) in files {
        zip.add(name, data);
    }
    zip.finish()
}

/// Two black boxes with a connection point each and a line of the project below.
fn multi_line() -> Vec<u8> {
    let frame = "0 BLOCK|2 Symbol14_1|10 0|20 0|0 LWPOLYLINE|8 0|90 4|70 1|10 0|20 0|10 20|20 0|10 20|20 60|10 0|20 60|0 ENDBLK|";
    let boxes = format!("0 INSERT|66 1|2 Symbol14_1|8 0|10 0|20 0|{}0 SEQEND|0 INSERT|2 Symbol14_1|8 0|10 40|20 0|", attribute("DT_Name", "-K1", 0.0, 62.0));
    dxf(&format!("{PIN_BLOCK}{frame}"), &(boxes + &pin("1", "DI1", 8.0, 40.0) + &pin("2", "DO 1", 48.0, 40.0) + &line((2.0, 10.0), (6.0, 10.0))))
}

fn package() -> Vec<u8> {
    let commercial: Vec<u8> = [0xFF, 0xFE].into_iter().chain(COMMERCIAL.encode_utf16().flat_map(u16::to_le_bytes)).collect();
    archive(&[
        ("commercialdata.csv", &commercial),
        ("dxf/100-1/multi/100-1_A1.dxf", &multi_line()),
        ("dxf/100-1/panel/100-1_A6.dxf", &dxf("", &rectangle(5.0, 5.0, 12.0, 100.0))),
        ("dxf/100-1/panel/unnamed.dxf", &dxf("", &rectangle(5.0, 5.0, 12.0, 100.0))),
    ])
}

#[test]
fn a_dxf_package_gives_the_part_its_symbols_functions_and_front_view() {
    let bytes = package();
    assert_eq!(Format::of_archive(&bytes), Some(Format::PortalDrawings));
    let edz = read(&bytes, None, &[], &openecraft_parts::BUILT_IN).unwrap();
    let [part] = &edz.parts[..] else { panic!("one part") };
    assert_eq!((part.number.as_str(), part.manufacturer.as_str(), part.description.as_str(), part.note.as_str()), ("MAK.100-1", "MAK", "Module, 2 inputs", "Second"));
    assert_eq!(part.tech_data, "Weight: 0.1 kg");
    assert_eq!(part.links.len(), 1);
    assert_eq!((part.width, part.height), (12.0, 100.0));
    assert_eq!(part.functions.iter().map(|f| (f.kind, f.pins.as_str(), f.description.as_str())).collect::<Vec<_>>(), [(FnKind::PlcInput, "1", "DI1"), (FnKind::PlcOutput, "2", "DO 1")]);
    assert_eq!(edz.files.len(), 3, "the drawings stay files of the part");
    let variants: Vec<ema::Variant> = part.eplan_variants.iter().filter(|v| v["symbol"].is_object()).map(|v| serde_json::from_value((**v).clone()).unwrap()).collect();
    let [one, two] = &variants[..] else { panic!("a symbol for each black box") };
    assert_eq!((one.symbol.letter.as_str(), one.symbol.pins[0].label.as_str(), one.symbol.pins[0].pos), ("K", "1", p(8.0, 20.0)));
    assert_eq!((two.symbol.pins[0].label.as_str(), two.symbol.pins[0].pos), ("2", p(8.0, 20.0)));
    assert_ne!(one.symbol.key, two.symbol.key);
    assert_eq!(one.symbol.prims.len(), 2, "the line of the point and the frame: the box ends below its lowest point");
    assert!(part.eplan_variants.iter().any(|v| v["source"] == "unnamed.dxf" && v["error"].is_string()));
}

#[test]
fn a_drawing_of_an_unknown_part_is_given_to_none() {
    let two = COMMERCIAL.to_string() + "MAK.200-1,MAK,Maker Ltd,T2,200-1,PLC,Other,,,,\r\n";
    let bytes = archive(&[("commercialdata.csv", two.as_bytes()), ("dxf\\999\\1\\999_A1.dxf", &multi_line())]);
    assert_eq!(Format::of_archive(&bytes), Some(Format::PortalDrawings));
    let edz = read(&bytes, None, &[], &openecraft_parts::BUILT_IN).unwrap();
    assert_eq!(edz.parts.len(), 2, "known by paths with backslashes, too");
    assert!(edz.parts.iter().all(|p| p.functions.is_empty()));
    assert!(edz.parts[0].eplan_variants[0]["error"].is_string());
}

#[test]
fn fields_in_quotes_hold_commas_and_line_breaks() {
    assert_eq!(records("a,\"b,\"\"c\"\"\nd\"\r\n\r\n#x\ne,f"), [vec!["a", "b,\"c\"\nd"], vec!["e", "f"]]);
}
