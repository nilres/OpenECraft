use super::*;
use openecraft_base::zip::ZipWriter;

const LIST: &str = r#"[{"number": " P-1 ", "typeName": "T", "manufacturerName": "Maker", "weight": "105 g", "descriptionOne": "One", "descriptionTwo": "Two",
    "translateName": {"DE": "Eins", "EN": "One"}, "cabinet": {"width": 2, "height": "1,5", "length": 1},
    "detail3D": {"obj3DPath": "Models\\Box.obj", "rotateZ": 90, "mirrorX": true}, "externalDocuments": "https://example.com/p1",
    "attributes": [{"name": "Voltage", "textValue": "24 V"}, {"name": "Slots", "numberValue": 3}, {"name": "Empty", "numberValue": 0}]}]"#;
const BOX: &str = "v 0 0 0\nv 1 0 0\nv 1 2 0\nv 0 0 1\nusemtl red_ffFF0102\nf 1 2 3\nf 1/1 2/1 -1/1\n";

fn package(files: &[(&str, &str)]) -> Vec<u8> {
    let mut z = ZipWriter::new("2026-01-02");
    z.add("info.xml", b"<Info/>");
    files.iter().for_each(|(n, d)| z.add(n, d.as_bytes()));
    z.finish()
}

#[test]
fn a_part_is_read_from_the_list_with_its_model() {
    let read = read(&package(&[("Data/part.json", LIST), ("3DObjects/Models/box.obj", BOX), ("3DObjects/Models/box.mtl", "newmtl red_ffFF0102\nKd 0 0 0\n")])).unwrap();
    let p = &read.parts[0];
    assert_eq!((p.number.as_str(), p.description.as_str(), p.note.as_str(), p.manufacturer.as_str()), ("P-1", "Eins", "One\nTwo", "Maker"));
    assert_eq!((p.descriptions["en"].as_str(), p.weight, p.width, p.height, p.depth), ("One", 0.105, 2.0, 1.5, 1.0));
    assert_eq!((p.tech_data.as_str(), p.links[0].url.as_str()), ("Slots=3; Voltage=24 V", "https://example.com/p1"));
    let m = p.model_3d.as_ref().unwrap();
    assert_eq!((m.size(), m.colors.as_slice()), ([2.0, 1.0, 1.0], [[255, 1, 2]; 2].as_slice()));
    assert_eq!(read.losses.len(), 0, "{:?}", read.losses);
}

#[test]
fn what_the_package_lacks_is_named() {
    let read = read(&package(&[("part.json", LIST)])).unwrap();
    assert!(read.parts[0].model_3d.is_none());
    assert_eq!(read.losses.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), ["3D model of a part not in the package"]);
}

#[test]
fn packages_are_found_in_an_archive() {
    let mut z = ZipWriter::new("2026-01-02");
    z.add("a/part.wspak", &package(&[("part.json", LIST)]));
    z.add("a/part.dwg", b"x");
    let read = read(&z.finish()).unwrap();
    assert_eq!((read.parts.len(), read.losses.len()), (1, 2));
    assert!(super::read(&ZipWriter::new("2026-01-02").finish()).is_err());
}

#[test]
fn weights_are_kilograms() {
    for (from, to) in [(json!("105 g"), 0.105), (json!("1,5 kg"), 1.5), (json!(0.2), 0.2), (Value::Null, 0.0)] {
        assert_eq!(kilograms(Some(&from)), to, "{from}");
    }
}

#[test]
fn a_mirrored_face_keeps_its_outside() {
    let mut m = mesh("v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3", "").unwrap();
    turn(&mut m, [0, 0, 0], [true, false, false]);
    let [a, b, c] = m.triangles[0].map(|i| m.vertices[i as usize]);
    let z = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    assert!(z > 0.0 && m.colors.is_empty());
}
