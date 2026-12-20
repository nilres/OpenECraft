use super::*;
use crate::fsys::MemoryFs;
use openecraft_parts::quality::Severity;

fn part(number: &str) -> Part {
    Part { number: number.into(), description: "Contactor".into(), manufacturer: "ACME".into(), licence: "Datasheet of ACME".into(), ..Default::default() }
}

/// A parts folder with `parts` in a new memory file system.
fn folder(parts: &[Part]) -> (MemoryFs, &'static Path) {
    let fs = MemoryFs::new();
    let dir = Path::new("/catalog");
    fs.create_dir_all(&dir.join(PARTS)).unwrap();
    write(&fs, dir, parts).unwrap();
    (fs, dir)
}

fn checks(fs: &MemoryFs, dir: &Path) -> Vec<(String, &'static str)> {
    check(fs, dir).into_iter().map(|f| (f.file, f.finding.check)).collect()
}

#[test]
fn a_folder_written_as_a_project_writes_its_parts_passes() {
    let (fs, dir) = folder(&[part("ACME.K1"), part("ACME.k2"), part("CON")]);
    assert_eq!(fs.read(&dir.join("parts/ACME/K1.json")).ok().and_then(|b| library::read_part(&b)).map(|p| p.number), Some("ACME.K1".into()));
    assert_eq!(check(&fs, dir), Vec::new());
}

#[test]
fn a_file_that_is_no_part_or_not_named_by_its_number_is_an_error() {
    let (fs, dir) = folder(&[part("ACME.K1"), part("ACME.K2")]);
    fs.rename(&dir.join("parts/ACME/K2.json"), &dir.join("parts/ACME/K9.json")).unwrap();
    fs.write(&dir.join("parts/ACME/broken.json"), b"{ \"number\": \"ACME.X\" }\n").unwrap();
    // A model beside a part is no part file.
    fs.write(&dir.join("parts/ACME/K1.mesh.json"), b"{}").unwrap();
    assert_eq!(checks(&fs, dir), vec![("parts/ACME/K9.json".into(), "file_name"), ("parts/ACME/broken.json".into(), "read")]);
}

#[test]
fn a_file_not_laid_out_as_a_project_writes_it_is_an_error() {
    let (fs, dir) = folder(&[part("ACME.K1")]);
    let path = dir.join("parts/ACME/K1.json");
    let value: serde_json::Value = serde_json::from_slice(&fs.read(&path).unwrap()).unwrap();
    fs.write(&path, serde_json::to_string(&value).unwrap().as_bytes()).unwrap();
    assert_eq!(checks(&fs, dir), vec![("parts/ACME/K1.json".into(), "canonical")]);
}

#[test]
fn a_file_with_the_line_ends_of_windows_is_written_as_a_project_writes_it() {
    // A checkout by git with `core.autocrlf` (Git for Windows) writes `\r\n`.
    let (fs, dir) = folder(&[part("ACME.K1")]);
    let path = dir.join("parts/ACME/K1.json");
    let text = String::from_utf8(fs.read(&path).unwrap()).unwrap();
    assert!(text.contains('\n') && !text.contains('\r'));
    fs.write(&path, text.replace('\n', "\r\n").as_bytes()).unwrap();
    assert_eq!(check(&fs, dir), Vec::new());
}

#[test]
fn the_findings_of_the_parts_name_their_files() {
    let (fs, dir) = folder(&[part("ACME.K1"), Part { licence: String::new(), ..part("ACME.K2") }]);
    let found = check(&fs, dir);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!((found[0].file.as_str(), found[0].number.as_str(), found[0].finding.check, found[0].finding.severity), ("parts/ACME/K2.json", "ACME.K2", "part", Severity::Error));
}

#[test]
fn the_parts_take_the_licence_of_the_catalog_and_a_catalog_that_does_not_read_is_named() {
    let (fs, dir) = folder(&[Part { licence: String::new(), ..part("ACME.K1") }]);
    fs.write(&dir.join(CATALOG), br#"{ "catalog": { "id": "acme", "licence": "Datasheets of ACME" } }"#).unwrap();
    assert_eq!(check(&fs, dir), Vec::new());
    fs.write(&dir.join(CATALOG), b"{ \"catalog\": ").unwrap();
    assert_eq!(checks(&fs, dir), vec![(CATALOG.to_string(), "read"), ("parts/ACME/K1.json".into(), "part")]);
}

/// #1071: the bundled catalogs are parts folders that pass the gate, and their parts are the
/// ones the project's reader of part files reads from them.
#[test]
fn the_bundled_catalogs_are_parts_folders_that_pass() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../openecraft-parts/catalogs");
    for id in openecraft_parts::bundled::ids() {
        let dir = root.join(id);
        let found = check(&crate::fsys::Native, &dir);
        assert!(found.is_empty(), "{id}: {found:?}");
        let mut read: Vec<String> = walk_listed(&crate::fsys::Native, &dir.join(PARTS)).into_iter().filter_map(|(path, _)| library::read_part(&std::fs::read(path).unwrap())).map(|p| p.number).collect();
        let mut loaded: Vec<String> = openecraft_parts::bundled::load(id).unwrap().parts.into_iter().map(|p| p.number).collect();
        read.sort();
        loaded.sort();
        assert!(!read.is_empty());
        assert_eq!(read, loaded, "{id}");
    }
}
