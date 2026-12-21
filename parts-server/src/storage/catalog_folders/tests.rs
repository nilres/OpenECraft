use super::*;
use crate::storage::tests::temp_file;
use crate::storage::{JsonBackend, SqliteBackend, Store};
use openecraft_parts::api::PartQuery;
use openecraft_parts::portal::{AttachmentKind, ChangeKind};
use openecraft_parts::{base64, default_catalog, Mesh3d, Shared};

fn part(number: &str, catalog: &str) -> Part {
    Part { number: number.into(), description: format!("Relay {number}"), manufacturer: "Acme".into(), catalog: catalog.into(), ..Default::default() }
}

/// A database of parts of several kinds: of catalogs with plain and other ids and of none, a
/// number in lower case, a picture, a 3D model, an attachment, and a history.
fn database(path: &Path) -> Store {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut store = Store::with_backend(Box::new(SqliteBackend::open(path).unwrap()), default_catalog()).unwrap();
    store.put_catalog(Catalog { id: "acme".into(), name: "Acme".into(), manufacturer: "Acme".into(), licence: "CC0".into(), ..Default::default() }).unwrap();
    store.put_catalog(Catalog { id: "Acme Ü/2".into(), name: "Acme 2".into(), ..Default::default() }).unwrap();
    let mesh = Mesh3d { vertices: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.5]], triangles: vec![[0, 1, 2]], ..Default::default() };
    let parts = vec![
        Part { picture: base64::encode(b"\xff\xd8 not quite a jpeg"), model_3d: Some(Shared::new(mesh)), voltage: "24 V".into(), price: 12.5, ..part("ACME.K1", "acme") },
        part("ACME.k2", "acme"),
        part("ACME.K3", "Acme Ü/2"),
        part("LOOSE.1", ""),
    ];
    store.put_parts("ann", parts).unwrap();
    store.put_parts("bob", vec![Part { description: "Relay ACME.K3, changed".into(), ..part("ACME.K3", "Acme Ü/2") }]).unwrap();
    store.attach("ann", "ACME.K1", "sheet.pdf", None, b"%PDF-1".to_vec()).unwrap();
    store
}

fn queries() -> Vec<PartQuery> {
    let q = |text: &str| PartQuery { q: Some(text.into()), limit: Some(50), ..Default::default() };
    vec![
        PartQuery { limit: Some(50), ..Default::default() },
        q("relay"),
        q("acme k1"),
        q("changed"),
        q("nothing like it"),
        PartQuery { catalog: Some("acme".into()), limit: Some(50), ..Default::default() },
        PartQuery { manufacturer: Some("Acme".into()), limit: Some(2), offset: Some(1), ..Default::default() },
    ]
}

fn hits(store: &Store) -> Vec<openecraft_parts::portal::SearchResult> {
    queries().iter().map(|q| store.search(q).unwrap()).collect()
}

fn on_folders(path: &Path, dir: &Path) -> Store {
    Store::with_backend(attach(Box::new(SqliteBackend::open(path).unwrap()), dir).unwrap(), Vec::new()).unwrap()
}

#[test]
fn a_database_is_copied_into_parts_folders_with_every_part_as_it_was() {
    let path = temp_file("parts.sqlite");
    let store = database(&path);
    let before = store.all().unwrap();
    let history = store.history("ACME.K3").unwrap();
    let searched = hits(&store);
    let revision = store.revision;
    drop(store);
    let dir = path.with_extension("parts");
    let store = on_folders(&path, &dir);
    assert!(dir.join(MARKER).is_file());
    assert!(dir.join("acme").join(CATALOG).is_file() && dir.join("_").join(PARTS).is_dir());
    assert!(dir.join("acme/parts/ACME/K1.mesh.json").is_file() && dir.join("acme/parts/ACME/K1.jpg").is_file(), "the models beside the part");
    assert_eq!(store.all().unwrap(), before, "every part identical");
    assert_eq!(store.revision, revision);
    assert_eq!(store.history("ACME.K3").unwrap(), history);
    assert_eq!(hits(&store), searched, "the same hits");
    assert_eq!(store.catalog("acme").unwrap().map(|c| (c.parts, c.licence)), Some((2, "CC0".into())));
    assert_eq!(store.catalog("Acme Ü/2").unwrap().map(|c| c.parts), Some(1));
    let file = &store.get("ACME.K1").unwrap().unwrap().attachments[0];
    assert_eq!(store.file(&file.id).unwrap().unwrap().data, b"%PDF-1", "the files stay in the database");
    drop(store);
    // The database keeps its parts; the folders are not copied again.
    assert_eq!(SqliteBackend::open(&path).unwrap().count().unwrap(), before.len());
    let store = on_folders(&path, &dir);
    assert_eq!(store.all().unwrap(), before);
    std::fs::remove_dir_all(path.parent().unwrap()).ok();
}

#[test]
fn a_copy_that_fails_leaves_the_server_on_the_database() {
    let path = temp_file("parts.sqlite");
    let mut store = database(&path);
    store.put_parts("ann", vec![Part { picture: "no base64 at all!".into(), ..part("BAD.1", "acme") }]).unwrap();
    let before = store.all().unwrap();
    drop(store);
    let dir = path.with_extension("parts");
    let backend = attach(Box::new(SqliteBackend::open(&path).unwrap()), &dir).unwrap();
    assert_eq!(backend.count().unwrap(), before.len());
    assert!(!dir.join(MARKER).exists() && !dir.exists() && !dir.with_extension("copying").exists(), "nothing left of the copy");
    let store = Store::with_backend(backend, Vec::new()).unwrap();
    assert_eq!(store.all().unwrap(), before);
    // A folder that is not empty is not written into.
    std::fs::create_dir_all(dir.join("mine")).unwrap();
    store.into_backend();
    let mut db = SqliteBackend::open(&path).unwrap();
    db.commit(Change { revision: db.revision() + 1, deleted: vec!["BAD.1".into()], ..Default::default() }).unwrap();
    let backend = attach(Box::new(db), &dir).unwrap();
    assert!(!dir.join(MARKER).exists());
    assert_eq!(backend.count().unwrap(), before.len() - 1);
    std::fs::remove_dir_all(path.parent().unwrap()).ok();
}

#[test]
fn the_index_is_rebuilt_from_the_part_files_when_deleted() {
    let path = temp_file("parts.sqlite");
    let dir = path.with_extension("parts");
    drop(database(&path));
    let store = on_folders(&path, &dir);
    let searched = hits(&store);
    let dashboard = store.dashboard(0).unwrap();
    drop(store);
    for folder in std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).filter(|p| p.is_dir()) {
        let cache = folder.join(".cache");
        assert!(cache.join("parts-server-index.json").is_file(), "{}", folder.display());
        std::fs::remove_dir_all(cache).unwrap();
    }
    let mut store = on_folders(&path, &dir);
    assert_eq!(store.reindex().unwrap(), 0, "a rebuilt index is no change, also of parts without history");
    assert_eq!(hits(&store), searched);
    let again = store.dashboard(0).unwrap();
    assert_eq!((again.coverage.model_3d, again.files, again.file_size), (dashboard.coverage.model_3d, dashboard.files, dashboard.file_size), "models and files counted as before");
    assert!(dir.join("acme/.cache/parts-server-index.json").is_file());
    std::fs::remove_dir_all(path.parent().unwrap()).ok();
}

/// The text of a part file with its description replaced.
fn edit(file: &Path, from: &str, to: &str) {
    let text = std::fs::read_to_string(file).unwrap();
    assert!(text.contains(from), "{text}");
    std::fs::write(file, text.replace(from, to)).unwrap();
}

#[test]
fn a_part_file_edited_on_disk_is_served_after_reindex() {
    let path = temp_file("parts.sqlite");
    let dir = path.with_extension("parts");
    drop(database(&path));
    let mut store = on_folders(&path, &dir);
    assert_eq!(store.reindex().unwrap(), 0, "the server's own files");
    let revision = store.revision;
    edit(&dir.join("acme/parts/ACME/K1.json"), "Relay ACME.K1", "Relay ACME.K1 edited by xyzhand");
    let found = |store: &Store| store.search(&PartQuery { q: Some("xyzhand".into()), ..Default::default() }).unwrap().parts.into_iter().map(|p| p.number).collect::<Vec<_>>();
    assert!(found(&store).is_empty(), "not before the files are read again");
    assert_eq!(store.reindex().unwrap(), 1);
    assert_eq!(store.revision, revision + 1);
    assert_eq!(store.get("ACME.K1").unwrap().unwrap().description, "Relay ACME.K1 edited by xyzhand");
    assert_eq!(found(&store), ["ACME.K1"]);
    let entry = &store.history("ACME.K1").unwrap()[0];
    assert_eq!((entry.user.as_str(), entry.change, entry.revision), ("", ChangeKind::Changed, revision + 1), "a history entry naming no user");
    // Removed on disk.
    std::fs::remove_file(dir.join("_/parts/LOOSE/1.json")).unwrap();
    assert_eq!(store.reindex().unwrap(), 1);
    assert!(store.get("LOOSE.1").unwrap().is_none());
    assert_eq!(store.history("LOOSE.1").unwrap()[0].change, ChangeKind::Deleted);
    // Edited while the server was stopped; its own changes before the stop are no edits.
    store.put_parts("ann", vec![part("NEW.1", "acme")]).unwrap();
    drop(store);
    edit(&dir.join("acme/parts/ACME/K1.json"), "edited by xyzhand", "edited again");
    let mut store = on_folders(&path, &dir);
    assert_eq!(store.reindex().unwrap(), 1);
    assert_eq!(store.history("ACME.K1").unwrap()[0].user, "");
    assert_eq!(store.history("NEW.1").unwrap()[0].user, "ann");
    // Added while the server was stopped.
    drop(store);
    let added = dir.join("acme/parts/ADDED/1.json");
    std::fs::create_dir_all(added.parent().unwrap()).unwrap();
    std::fs::copy(dir.join("acme/parts/NEW/1.json"), &added).unwrap();
    edit(&added, "NEW.1", "ADDED.1");
    let mut store = on_folders(&path, &dir);
    assert_eq!(store.reindex().unwrap(), 1);
    assert_eq!(store.history("ADDED.1").unwrap()[0].change, ChangeKind::Created);
    let p = store.get("ADDED.1").unwrap().unwrap();
    assert_eq!(p.revision, store.revision, "the revision of the change, for the update checks");
    std::fs::remove_dir_all(path.parent().unwrap()).ok();
}

#[test]
fn a_part_file_removed_while_the_server_was_stopped_gets_a_deleted_entry() {
    let path = temp_file("parts.sqlite");
    let dir = path.with_extension("parts");
    drop(database(&path));
    let mut store = on_folders(&path, &dir);
    assert_eq!(store.reindex().unwrap(), 0);
    // Deleted through the server before the stop: no second entry.
    assert!(store.delete("ann", "ACME.k2").unwrap());
    drop(store);
    std::fs::remove_file(dir.join("_/parts/LOOSE/1.json")).unwrap();
    let mut store = on_folders(&path, &dir);
    assert_eq!(store.reindex().unwrap(), 1);
    assert!(store.get("LOOSE.1").unwrap().is_none());
    let history = store.history("LOOSE.1").unwrap();
    assert_eq!((history[0].change, history[0].user.as_str()), (ChangeKind::Deleted, ""));
    assert_eq!(store.history("ACME.k2").unwrap().iter().filter(|e| e.change == ChangeKind::Deleted).count(), 1);
    drop(store);
    let mut store = on_folders(&path, &dir);
    assert_eq!(store.reindex().unwrap(), 0, "once");
    std::fs::remove_dir_all(path.parent().unwrap()).ok();
}

#[test]
fn a_3d_model_added_beside_an_unchanged_part_file_is_counted() {
    let path = temp_file("parts.sqlite");
    let dir = path.with_extension("parts");
    drop(database(&path));
    let mut store = on_folders(&path, &dir);
    store.reindex().unwrap();
    let models = store.dashboard(0).unwrap().coverage.model_3d;
    drop(store);
    std::fs::copy(dir.join("acme/parts/ACME/K1.mesh.json"), dir.join("_/parts/LOOSE/1.mesh.json")).unwrap();
    let mut store = on_folders(&path, &dir);
    assert_eq!(store.reindex().unwrap(), 0, "the part file is unchanged");
    assert_eq!(store.dashboard(0).unwrap().coverage.model_3d, models + 1);
    drop(store);
    std::fs::remove_file(dir.join("_/parts/LOOSE/1.mesh.json")).unwrap();
    let store = on_folders(&path, &dir);
    assert_eq!(store.dashboard(0).unwrap().coverage.model_3d, models);
    std::fs::remove_dir_all(path.parent().unwrap()).ok();
}

#[test]
fn changes_after_the_copy_are_kept_in_the_folders() {
    let path = temp_file("parts.sqlite");
    let dir = path.with_extension("parts");
    drop(database(&path));
    let mut store = on_folders(&path, &dir);
    // Moved to another catalog: its file moves to that folder.
    store.put_parts("ann", vec![part("LOOSE.1", "acme")]).unwrap();
    assert!(!dir.join("_/parts/LOOSE/1.json").exists() && dir.join("acme/parts/LOOSE/1.json").is_file());
    // An attachment added now is not taken as unused by the clean-up.
    let p = store.attach("ann", "ACME.k2", "manual.pdf", Some(AttachmentKind::Manual), b"%PDF-2".to_vec()).unwrap().unwrap();
    store.collect_garbage().unwrap();
    assert!(store.file(&p.attachments[0].id).unwrap().is_some());
    // A backup has the parts as they are now.
    let backup = store.backup(&Default::default()).unwrap();
    let copy = temp_file("backup.sqlite");
    std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
    std::fs::write(&copy, backup).unwrap();
    let copy_store = Store::with_backend(Box::new(SqliteBackend::open(&copy).unwrap()), Vec::new()).unwrap();
    assert_eq!(copy_store.get("LOOSE.1").unwrap().unwrap().catalog, "acme");
    assert_eq!(copy_store.get("ACME.k2").unwrap().unwrap().attachments.len(), 1);
    // A deleted catalog keeps its parts, as before.
    store.delete_catalog("acme").unwrap();
    assert!(!dir.join("acme").join(CATALOG).exists() && store.get("ACME.K1").unwrap().is_some());
    std::fs::remove_dir_all(path.parent().unwrap()).ok();
    std::fs::remove_dir_all(copy.parent().unwrap()).ok();
}

#[test]
fn a_part_deleted_after_the_copy_is_gone_from_the_database_too() {
    let path = temp_file("parts.sqlite");
    let dir = path.with_extension("parts");
    drop(database(&path));
    let mut store = on_folders(&path, &dir);
    let file = store.get("ACME.K1").unwrap().unwrap().attachments[0].id.clone();
    assert!(store.remove("root", "ACME.K1", "licence expired").unwrap());
    assert!(store.delete("ann", "ACME.k2").unwrap());
    assert!(store.file(&file).unwrap().is_none(), "the file only the removed part used is cleaned up");
    // Removed on disk.
    std::fs::remove_file(dir.join("_/parts/LOOSE/1.json")).unwrap();
    assert_eq!(store.reindex().unwrap(), 1);
    drop(store);
    let db = SqliteBackend::open(&path).unwrap();
    for number in ["ACME.K1", "ACME.k2", "LOOSE.1"] {
        assert!(db.part(number).unwrap().is_none(), "{number} is not kept in the database");
    }
    assert!(db.part("ACME.K3").unwrap().is_some(), "the other parts stay there");
    drop(db);
    std::fs::remove_dir_all(path.parent().unwrap()).ok();
}

#[test]
fn a_new_server_installs_the_bundled_catalogs_as_parts_folders() {
    let path = temp_file("new.sqlite");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let dir = path.with_extension("parts");
    let store = Store::open_with_parts(crate::storage::StorageKind::Sqlite, &path, Some(&dir)).unwrap();
    let bundles = crate::bundled::all().unwrap();
    for b in &bundles {
        let folder = dir.join(folder_of(&b.catalog.id));
        assert!(folder.join(CATALOG).is_file(), "{}", b.catalog.id);
        let gate = parts_folder::check(FS, &folder);
        assert!(gate.iter().all(|f| !f.finding.check.eq("file_name") && !f.finding.check.eq("canonical") && !f.finding.check.eq("stray")), "{}: {gate:?}", b.catalog.id);
        assert_eq!(parts_folder::read(FS, &folder).len(), b.parts.len(), "{}", b.catalog.id);
    }
    let count = store.count().unwrap();
    drop(store);
    let store = Store::open_with_parts(crate::storage::StorageKind::Sqlite, &path, Some(&dir)).unwrap();
    assert_eq!(store.count().unwrap(), count);
    std::fs::remove_dir_all(path.parent().unwrap()).ok();
}

#[test]
fn a_new_database_beside_parts_folders_with_parts_takes_them_as_they_are() {
    let path = temp_file("new.sqlite");
    let dir = path.with_extension("parts");
    let abb = crate::bundled::load("abb").unwrap();
    let edited = Part { description: "Edited in the checkout".into(), ..abb.parts[0].clone() };
    parts_folder::write(FS, &dir.join("abb"), std::slice::from_ref(&edited)).unwrap();
    let mut store = Store::open_with_parts(crate::storage::StorageKind::Sqlite, &path, Some(&dir)).unwrap();
    assert_eq!(store.reindex().unwrap(), 0);
    assert_eq!(store.count().unwrap(), 1, "neither the example nor the bundled catalogs");
    assert_eq!(store.get(&edited.number).unwrap(), Some(edited));
    std::fs::remove_dir_all(path.parent().unwrap()).ok();
}

#[test]
fn a_json_database_is_copied_too() {
    let path = temp_file("parts.json");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut store = Store::with_backend(Box::new(JsonBackend::open(&path).unwrap()), default_catalog()).unwrap();
    store.put_parts("ann", vec![part("J.1", "")]).unwrap();
    let before = store.all().unwrap();
    drop(store);
    let dir = path.with_extension("parts");
    let store = Store::with_backend(attach(Box::new(JsonBackend::open(&path).unwrap()), &dir).unwrap(), Vec::new()).unwrap();
    assert_eq!(store.all().unwrap(), before);
    assert!(dir.join(MARKER).is_file(), "the marker, as JSON databases keep no notes");
    std::fs::remove_dir_all(path.parent().unwrap()).ok();
}

#[test]
fn catalog_folders_have_plain_names() {
    assert_eq!(folder_of("ABB"), "abb");
    assert_eq!(folder_of("phoenix_contact"), "phoenix_contact");
    assert_eq!(folder_of(""), "_");
    for odd in ["_", "con", "COM1", "../x", "Acme Ü/2", ".cache"] {
        let folder = folder_of(odd);
        assert!(folder.contains('~') && !folder.contains(['/', '\\', '.']), "{odd}: {folder}");
    }
    assert_ne!(folder_of("a b"), folder_of("a_b"));
}

/// Start (open and index) and a search of a large catalog, on the database alone and on parts
/// folders: `cargo test --release -p openecraft-parts-server folders_benchmark -- --ignored --nocapture`.
#[test]
#[ignore]
fn folders_benchmark() {
    let n: usize = std::env::var("PARTS").ok().and_then(|v| v.parse().ok()).unwrap_or(20_000);
    let path = temp_file("bench.sqlite");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut store = Store::with_backend(Box::new(SqliteBackend::open(&path).unwrap()), Vec::new()).unwrap();
    let parts: Vec<Part> = (0..n)
        .map(|i| Part {
            type_number: format!("K{i:06}"),
            voltage: ["24 V", "230 V"][i % 2].into(),
            tech_data: format!("Poles: {}\nRated current: {} A", 1 + i % 4, 6 + i % 10),
            ..part(&format!("ACME.K{i:06}"), ["acme", "beta", "gamma"][i % 3])
        })
        .collect();
    for chunk in parts.chunks(5_000) {
        store.put_parts("bench", chunk.to_vec()).unwrap();
    }
    drop(store);
    let query = PartQuery { q: Some("relay k0123".into()), attributes: vec![("Poles".into(), "2".into())], limit: Some(50), ..Default::default() };
    let time = |label: &str, open: &dyn Fn() -> Store| {
        let started = std::time::Instant::now();
        let mut store = open();
        assert_eq!(store.reindex().unwrap(), 0);
        assert_eq!(store.warm_up().unwrap(), n);
        let start = started.elapsed();
        let started = std::time::Instant::now();
        let result = store.search(&query).unwrap();
        let search = started.elapsed();
        println!("{label}: start {:.2} s, search {:.1} ms ({} hits)", start.as_secs_f64(), search.as_secs_f64() * 1000.0, result.total);
        result
    };
    let before = time("database", &|| Store::with_backend(Box::new(SqliteBackend::open(&path).unwrap()), Vec::new()).unwrap());
    let dir = path.with_extension("parts");
    let started = std::time::Instant::now();
    drop(on_folders(&path, &dir));
    println!("copy into parts folders: {:.1} s", started.elapsed().as_secs_f64());
    let after = time("parts folders", &|| on_folders(&path, &dir));
    assert_eq!(after, before);
    for folder in std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).filter(|p| p.is_dir()) {
        std::fs::remove_dir_all(folder.join(".cache")).unwrap();
    }
    time("parts folders, index deleted", &|| on_folders(&path, &dir));
    std::fs::remove_dir_all(path.parent().unwrap()).ok();
}
