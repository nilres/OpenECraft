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
    check(fs, dir, true).into_iter().map(|f| (f.file, f.finding.check)).collect()
}

#[test]
fn a_folder_written_as_a_project_writes_its_parts_passes() {
    let (fs, dir) = folder(&[part("ACME.K1"), part("ACME.k2"), part("CON")]);
    assert_eq!(fs.read(&dir.join("parts/ACME/K1.json")).ok().and_then(|b| library::read_part(&b)).map(|p| p.number), Some("ACME.K1".into()));
    assert_eq!(check(&fs, dir, true), Vec::new());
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
    assert_eq!(check(&fs, dir, true), Vec::new());
}

#[test]
fn the_findings_of_the_parts_name_their_files() {
    let (fs, dir) = folder(&[part("ACME.K1"), Part { licence: String::new(), ..part("ACME.K2") }]);
    let found = check(&fs, dir, true);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!((found[0].file.as_str(), found[0].number.as_str(), found[0].finding.check, found[0].finding.severity), ("parts/ACME/K2.json", "ACME.K2", "part", Severity::Error));
}

fn with_files() -> Part {
    let mesh = Mesh3d { vertices: vec![[0.0, 0.0, 0.0], [45.0, 0.0, 0.0], [0.0, 90.5, 0.0]], triangles: vec![[0, 1, 2]], colors: Vec::new() };
    let server = Attachment { id: "f-17".into(), name: "manual.pdf".into(), kind: AttachmentKind::Manual, size: 3 };
    Part { picture: base64::encode(b"\xff\xd8 picture"), model_3d: Some(Shared::new(mesh)), attachments: vec![server], ..part("ACME.K1") }
}

#[test]
fn the_picture_and_the_model_go_beside_the_part_file_and_come_back_on_read() {
    let (fs, dir) = folder(&[with_files(), part("ACME.K2")]);
    assert_eq!(fs.read(&dir.join("parts/ACME/K1.jpg")).unwrap(), b"\xff\xd8 picture");
    assert!(fs.exists(&dir.join("parts/ACME/K1.mesh.json")));
    let stored = library::read_part(&fs.read(&dir.join("parts/ACME/K1.json")).unwrap()).unwrap();
    assert!(stored.picture.is_empty() && stored.model_3d.is_none());
    assert_eq!(stored.attachments, with_files().attachments, "attachments on a server stay in the part file");
    let read = read(&fs, dir);
    assert_eq!(read.iter().map(|p| p.number.as_str()).collect::<Vec<_>>(), ["ACME.K1", "ACME.K2"]);
    assert_eq!(read[0], with_files());
    assert_eq!(check(&fs, dir, true), Vec::new());
}

#[test]
fn other_files_of_a_part_are_attachments_by_their_folder() {
    let (fs, dir) = folder(&[part("ACME.K1")]);
    fs.create_dir_all(&dir.join("files/ACME/K1")).unwrap();
    fs.write(&dir.join("files/ACME/K1/sheet.pdf"), b"%PDF-").unwrap();
    let k1 = read(&fs, dir).remove(0);
    assert_eq!(k1.attachments, vec![Attachment { id: "files/ACME/K1/sheet.pdf".into(), name: "sheet.pdf".into(), kind: AttachmentKind::Datasheet, size: 5 }]);
    assert_eq!(check(&fs, dir, true), Vec::new());
    // Written again, the part file does not name the file of the folder.
    write(&fs, dir, &[k1]).unwrap();
    assert!(library::read_part(&fs.read(&dir.join("parts/ACME/K1.json")).unwrap()).unwrap().attachments.is_empty());
}

#[test]
fn a_file_of_no_part_and_a_picture_in_the_part_file_are_errors() {
    let (fs, dir) = folder(&[part("ACME.K1")]);
    fs.write(&dir.join("parts/ACME/K9.jpg"), b"jpg").unwrap();
    fs.write(&dir.join("parts/ACME/notes.txt"), b"text").unwrap();
    fs.create_dir_all(&dir.join("files/ACME/K9")).unwrap();
    fs.write(&dir.join("files/ACME/K9/sheet.pdf"), b"pdf").unwrap();
    fs.write(&dir.join("parts/ACME/K1.mesh.json"), b"[1, 2]").unwrap();
    assert_eq!(
        checks(&fs, dir),
        vec![("parts/ACME/K1.mesh.json".into(), "read"), ("parts/ACME/K9.jpg".into(), "stray"), ("parts/ACME/notes.txt".into(), "stray"), ("files/ACME/K9/sheet.pdf".into(), "stray")]
    );
    // A project's part file keeps its picture inside; in a parts folder it is beside it.
    let inline = Project { parts: vec![Part { picture: base64::encode(b"jpg"), ..part("ACME.K2") }], ..Default::default() };
    let mut files = split(&inline).unwrap();
    library::extract(&mut files).unwrap();
    fs.write(&dir.join("parts/ACME/K2.json"), &files[&format!("{}ACME/K2.json", library::part_dir())]).unwrap();
    assert!(checks(&fs, dir).contains(&("parts/ACME/K2.json".into(), "beside")));
}

#[test]
fn parts_that_would_take_one_file_are_refused_and_reported() {
    // `ACME.K1.MESH` would be written over the model of `ACME.K1` where case is ignored.
    let fs = MemoryFs::new();
    let dir = Path::new("/catalog");
    assert!(write(&fs, dir, &[with_files(), part("ACME.K1.MESH")]).unwrap_err().contains("ACME.K1.MESH"));
    assert!(write(&fs, dir, &[part("ACME.K1"), part("ACME.K1")]).unwrap_err().contains("same file"));
    assert!(!fs.exists(&dir.join("parts/ACME/K1.json")), "nothing is written");
    // Put there by another program, the part file in the model's place is named.
    let (fs, dir) = folder(&[part("ACME.K1")]);
    fs.write(&dir.join("parts/ACME/K1.mesh.json"), &fs.read(&dir.join("parts/ACME/K1.json")).unwrap()).unwrap();
    assert_eq!(checks(&fs, dir), vec![("parts/ACME/K1.mesh.json".into(), "clash")]);
}

#[test]
fn the_parts_take_the_licence_of_the_catalog_and_a_catalog_that_does_not_read_is_named() {
    let (fs, dir) = folder(&[Part { licence: String::new(), ..part("ACME.K1") }]);
    fs.write(&dir.join(CATALOG), br#"{ "catalog": { "id": "acme", "licence": "Datasheets of ACME" } }"#).unwrap();
    assert_eq!(check(&fs, dir, true), Vec::new());
    fs.write(&dir.join(CATALOG), b"{ \"catalog\": ").unwrap();
    assert_eq!(checks(&fs, dir), vec![(CATALOG.to_string(), "read"), ("parts/ACME/K1.json".into(), "part")]);
}

#[test]
fn a_path_named_in_a_part_file_is_not_taken() {
    let (fs, dir) = folder(&[part("ACME.K1")]);
    // Put there by hand or by another program: write never names a file of the folder.
    let secret = Attachment { id: "files/../../secret".into(), name: "secret".into(), kind: AttachmentKind::Other, size: 1 };
    let named = Project { parts: vec![Part { attachments: vec![secret], ..part("ACME.K2") }], ..Default::default() };
    let mut files = split(&named).unwrap();
    library::extract(&mut files).unwrap();
    fs.write(&dir.join("parts/ACME/K2.json"), &files[&format!("{}ACME/K2.json", library::part_dir())]).unwrap();
    assert_eq!(checks(&fs, dir), vec![("parts/ACME/K2.json".into(), "beside")]);
    assert!(read(&fs, dir).iter().all(|p| p.attachments.is_empty()));
}

#[test]
fn a_file_of_the_folder_that_is_not_in_it_is_refused_on_write() {
    // Left out of the part file, it would be lost.
    let fs = MemoryFs::new();
    let dir = Path::new("/catalog");
    let sheet = Attachment { id: "files/ACME/K1/sheet.pdf".into(), name: "sheet.pdf".into(), kind: AttachmentKind::Datasheet, size: 5 };
    let k1 = Part { attachments: vec![sheet], ..part("ACME.K1") };
    assert!(write(&fs, dir, std::slice::from_ref(&k1)).unwrap_err().contains("files/ACME/K1/sheet.pdf"));
    assert!(!fs.exists(&dir.join("parts/ACME/K1.json")), "nothing is written");
    // Another part's folder is not this part's.
    let k2 = Part { attachments: k1.attachments.clone(), ..part("ACME.K2") };
    fs.create_dir_all(&dir.join("files/ACME/K1")).unwrap();
    fs.write(&dir.join("files/ACME/K1/sheet.pdf"), b"%PDF-").unwrap();
    assert!(write(&fs, dir, &[k2]).is_err());
    write(&fs, dir, &[k1]).unwrap();
    assert_eq!(read(&fs, dir)[0].attachments.len(), 1);
}

/// #1071: the bundled catalogs are parts folders that pass the gate, and their parts are the
/// ones the project's reader of part files reads from them.
#[test]
fn the_bundled_catalogs_are_parts_folders_that_pass() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../openecraft-parts/catalogs");
    for id in openecraft_parts::bundled::ids() {
        let dir = root.join(id);
        let found = check(&crate::fsys::Native, &dir, true);
        assert!(found.is_empty(), "{id}: {found:?}");
        // `bundled::load` and `build.rs` take the part files only: a picture, model or other file
        // beside a bundled part would be lost until they read them too.
        let beside = read(&crate::fsys::Native, &dir).into_iter().filter(|p| !p.picture.is_empty() || p.model_3d.is_some() || p.attachments.iter().any(|a| a.id.starts_with(FILES))).map(|p| p.number).collect::<Vec<_>>();
        assert!(beside.is_empty(), "{id}: bundled::load does not read the files beside these parts yet: {beside:?}");
        let mut read: Vec<String> = walk_listed(&crate::fsys::Native, &dir.join(PARTS)).into_iter().filter_map(|(path, _)| library::read_part(&std::fs::read(path).unwrap())).map(|p| p.number).collect();
        let mut loaded: Vec<String> = openecraft_parts::bundled::load(id).unwrap().parts.into_iter().map(|p| p.number).collect();
        read.sort();
        loaded.sort();
        assert!(!read.is_empty());
        assert_eq!(read, loaded, "{id}");
    }
}

#[test]
fn sync_removes_the_files_of_parts_gone_and_writes_only_what_changed() {
    let (fs, dir) = folder(&[with_files(), part("ACME.K2"), part("ACME.K3")]);
    fs.write(&dir.join(CATALOG), b"{}").unwrap();
    fs.create_dir_all(&dir.join("files/ACME/K2")).unwrap();
    fs.write(&dir.join("files/ACME/K2/sheet.pdf"), b"%PDF-").unwrap();
    fs.write(&dir.join("parts/ACME/notes.txt"), b"mine").unwrap();
    // K1 loses its picture and model, K2 is deleted, K3 is renumbered to K4.
    let k1 = Part { picture: String::new(), model_3d: None, ..with_files() };
    let synced = sync(&fs, dir, &[k1.clone(), part("ACME.K4")]).unwrap();
    // K1's part file holds no picture or model: only K4 is written.
    assert_eq!(synced, Synced { written: 1, removed: 4, ..Synced::default() });
    assert_eq!(read(&fs, dir).iter().map(|p| p.number.as_str()).collect::<Vec<_>>(), ["ACME.K1", "ACME.K4"]);
    for gone in ["parts/ACME/K1.jpg", "parts/ACME/K1.mesh.json", "parts/ACME/K2.json", "parts/ACME/K3.json"] {
        assert!(!fs.exists(&dir.join(gone)), "{gone}");
    }
    // What is no part file stays: the catalog, the files of a part, other files.
    for kept in [CATALOG, "files/ACME/K2/sheet.pdf", "parts/ACME/notes.txt"] {
        assert!(fs.exists(&dir.join(kept)), "{kept}");
    }
    // Nothing changed: nothing written, also when a checkout made the line ends `\r\n`.
    let k4 = dir.join("parts/ACME/K4.json");
    let crlf = String::from_utf8(fs.read(&k4).unwrap()).unwrap().replace('\n', "\r\n");
    fs.write(&k4, crlf.as_bytes()).unwrap();
    assert_eq!(sync(&fs, dir, &[k1, part("ACME.K4")]).unwrap(), Synced::default());
}

#[test]
fn sync_refuses_clashing_parts_before_it_changes_anything() {
    let (fs, dir) = folder(&[part("ACME.K1")]);
    assert!(sync(&fs, dir, &[part("ACME.K2"), part("ACME.K2")]).is_err());
    assert_eq!(read(&fs, dir).iter().map(|p| p.number.as_str()).collect::<Vec<_>>(), ["ACME.K1"]);
}

#[test]
fn update_writes_the_edits_and_leaves_the_parts_others_added_or_changed() {
    let (fs, dir) = folder(&[with_files(), part("ACME.K2"), part("ACME.K3")]);
    // Another program adds K5 and changes K3 after the folder was read.
    write(&fs, dir, &[part("ACME.K5"), Part { description: "Changed elsewhere".into(), ..part("ACME.K3") }]).unwrap();
    // The edits: K1 loses its picture and model, K2 is deleted, K4 is new.
    let k1 = Part { picture: String::new(), model_3d: None, ..with_files() };
    let all = [k1.clone(), part("ACME.K3"), part("ACME.K4")];
    let synced = update(&fs, dir, &all, &[k1, part("ACME.K4")], &["ACME.K2".into()]).unwrap();
    assert_eq!(synced, Synced { written: 1, removed: 3, ..Synced::default() });
    let read = read(&fs, dir);
    assert_eq!(read.iter().map(|p| p.number.as_str()).collect::<Vec<_>>(), ["ACME.K1", "ACME.K3", "ACME.K4", "ACME.K5"]);
    assert_eq!(read[1].description, "Changed elsewhere");
    assert!(read[0].picture.is_empty() && read[0].model_3d.is_none());
    // A picture that is no base64 is left out and named; the part file is written.
    let bad = Part { picture: "not base64!".into(), ..part("ACME.K6") };
    let synced = update(&fs, dir, std::slice::from_ref(&bad), std::slice::from_ref(&bad), &[]).unwrap();
    assert_eq!(synced.skipped, ["ACME.K6"]);
    assert!(fs.exists(&dir.join("parts/ACME/K6.json")));
    // Clashes among all the parts are refused before anything changes.
    assert!(update(&fs, dir, &[part("ACME.K7"), part("ACME.K7")], &[part("ACME.K7")], &["ACME.K1".into()]).is_err());
    assert!(fs.exists(&dir.join("parts/ACME/K1.json")) && !fs.exists(&dir.join("parts/ACME/K7.json")));
}

#[test]
fn one_part_is_read_as_the_whole_folder_reads_it() {
    let (fs, dir) = folder(&[with_files(), part("ACME.K2")]);
    fs.create_dir_all(&dir.join("files/ACME/K2")).unwrap();
    fs.write(&dir.join("files/ACME/K2/sheet.pdf"), b"%PDF-").unwrap();
    fs.write(&dir.join(CATALOG), br#"{ "catalog": { "licence": "CC-BY 4.0" } }"#).unwrap();
    let mut no_licence = part("ACME.K3");
    no_licence.licence.clear();
    update(&fs, dir, &[no_licence.clone()], &[no_licence], &[]).unwrap();
    let licence = licence(&fs, dir);
    assert_eq!(licence, "CC-BY 4.0");
    for whole in read(&fs, dir) {
        let rel = format!("{PARTS}/{}.json", part_file::stem(&whole.number));
        assert_eq!(read_part(&fs, dir, &rel, &licence), Some(whole), "{rel}");
    }
    assert_eq!(read_part(&fs, dir, "parts/ACME/K1.mesh.json", ""), None, "a 3D model is no part");
}

#[test]
fn every_bundled_part_is_read_alone_as_the_folder_reads_it() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../openecraft-parts/catalogs");
    for id in openecraft_parts::bundled::ids() {
        let dir = root.join(id);
        let licence = licence(&crate::fsys::Native, &dir);
        for whole in read(&crate::fsys::Native, &dir) {
            let rel = format!("{PARTS}/{}.json", part_file::stem(&whole.number));
            assert_eq!(read_part(&crate::fsys::Native, &dir, &rel, &licence).as_ref(), Some(&whole), "{id}: {rel}");
        }
    }
}
