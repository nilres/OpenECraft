use crate::drawing::{dxf, rectangle};
use crate::zipped::{read, Format};
use openecraft_core::zip::ZipWriter;

fn archive(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = ZipWriter::new("2026-01-01T00:00:00Z");
    for (name, data) in files {
        zip.add(name, data);
    }
    zip.finish()
}

fn view_of(w: f32, h: f32) -> Vec<u8> {
    dxf("", &rectangle(10.0, 10.0, w, h))
}

#[test]
fn the_views_of_an_enclosure_give_its_size_and_that_of_its_plate() {
    let (front, side, plate) = (view_of(600.0, 800.0), view_of(210.0, 800.0), view_of(549.0, 770.0));
    let bytes = archive(&[("1500.000 (2)_front.dxf", &front), ("1500.000 (2)_left.dxf", &side), ("CAD_MPL_1500_front.dxf", &plate)]);
    assert_eq!(Format::of_archive(&bytes), Some(Format::Cad));
    let edz = read(&bytes, None, &[], &openecraft_parts::BUILT_IN).unwrap();
    let part = &edz.parts[0];
    assert_eq!((part.number.as_str(), part.subgroup.as_str()), ("1500.000", "Enclosure"));
    assert_eq!([part.width, part.height, part.depth], [600.0, 800.0, 210.0]);
    assert_eq!(part.tech_value("Mounting size"), Some("549 x 770"));
    assert!(part.model_2d.is_some());
}

#[test]
fn a_size_the_drawing_contradicts_is_left_open() {
    let mut front = b"0\nSECTION\n2\nHEADER\n9\n$EXTMIN\n10\n0\n20\n0\n9\n$EXTMAX\n10\n120\n20\n80\n0\nENDSEC\n".to_vec();
    front.extend(view_of(100.0, 80.0));
    let edz = read(&archive(&[("A_front.dxf", &front), ("A_top.dxf", &view_of(100.0, 40.0))]), None, &[], &openecraft_parts::BUILT_IN).unwrap();
    let part = &edz.parts[0];
    assert_eq!([part.width, part.height, part.depth], [0.0, 80.0, 40.0]);
    assert_eq!(part.eplan_variants[0]["source"], "A_front.dxf");
    assert_eq!(part.subgroup, "", "a device, no enclosure");
}

#[test]
fn a_model_in_an_archive_of_its_own_is_the_model_of_the_part() {
    let mesh = |_: &[u8], _: &dyn Fn(&str) -> bool| Ok(openecraft_parts::Mesh3d { vertices: vec![[1.0, 0.0, 0.0], [2.0, 0.0, 0.0], [1.0, 1.0, 0.0]], triangles: vec![[0, 1, 2]], ..Default::default() });
    let inner = archive(&[("X-1.stp", b"ISO-10303-21;")]);
    let edz = read(&archive(&[("X-1_stp.zip", &inner), ("readme.txt", b"")]), Some(mesh), &[], &openecraft_parts::BUILT_IN).unwrap();
    assert_eq!(edz.parts[0].number, "X-1");
    assert_eq!(edz.parts[0].model_3d.as_ref().map(|m| m.vertices[0]), Some([0.0; 3]));
    assert_eq!(edz.files.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["X-1.stp"]);
    let with_plates = archive(&[("CAD_MPL_X-1.stp", b""), ("X-1 (2).stp", b""), ("CAD_FPL_X-1.stp", b"")]);
    let edz = read(&with_plates, Some(mesh), &[], &openecraft_parts::BUILT_IN).unwrap();
    assert!(edz.parts[0].number == "X-1" && edz.parts[0].model_3d.is_some() && edz.files.len() == 3);
}

#[test]
fn several_models_are_no_part() {
    assert!(read(&archive(&[("a.stp", b""), ("b.stp", b"")]), None, &[], &openecraft_parts::BUILT_IN).is_err());
    assert!(read(&archive(&[("letter.txt", b"")]), None, &[], &openecraft_parts::BUILT_IN).is_err());
}
