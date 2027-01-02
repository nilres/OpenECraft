use openecraft_core::zip::ZipWriter;

const LIST: &str = r#"[{"number": "P-1", "manufacturerName": "Maker"}, {"number": "P-10", "manufacturerName": "Maker", "detail3D": {"obj3DPath": "Models\\Box.obj"}}]"#;

fn package() -> Vec<u8> {
    let mut z = ZipWriter::new("2026-01-02");
    z.add("info.xml", b"<Info/>");
    z.add("Data/part.json", LIST.as_bytes());
    z.finish()
}

#[test]
fn a_package_gives_its_parts_and_says_what_it_lacks() {
    use crate::report::Kind;
    let bytes = package();
    assert!(crate::package::is_zip(&bytes) && Kind::of(&bytes) == Kind::Wscad);
    let read = crate::zipped::read(&bytes, None, &[], &openecraft_parts::BUILT_IN).unwrap();
    assert_eq!(read.parts.iter().map(|p| p.number.as_str()).collect::<Vec<_>>(), ["P-1", "P-10"]);
    assert!(read.parts[0].eplan_variants.is_empty(), "the missing model is one of the other part");
    assert!(read.parts[1].eplan_variants[0]["error"].as_str().unwrap().contains("3D model"));
}

#[test]
fn the_archive_of_the_portal_is_read_too() {
    let mut z = ZipWriter::new("2026-01-02");
    z.add("a/part.wspak", &package());
    let bytes = z.finish();
    assert_eq!(crate::zipped::read(&bytes, None, &[], &openecraft_parts::BUILT_IN).unwrap().parts.len(), 2);
}
