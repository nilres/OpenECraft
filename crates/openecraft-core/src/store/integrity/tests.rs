use super::*;

#[test]
fn a_half_merged_file_is_named() {
    let merged = "{\n<<<<<<< HEAD\n  \"name\": \"A\"\n=======\n  \"name\": \"B\"\n>>>>>>> theirs\n}\n";
    let e = check_file("pages/1.2.json", merged.as_bytes()).unwrap_err();
    assert!(e.contains("pages/1.2.json") && e.contains("merge conflict"), "{e}");
    // diff3 style and Windows line ends too.
    let diff3 = "{\r\n<<<<<<< ours\r\n||||||| base\r\n=======\r\n>>>>>>> theirs\r\n}\r\n";
    assert!(check_file("project.json", diff3.as_bytes()).unwrap_err().contains("merge conflict"));
}

#[test]
fn damaged_json_is_named_and_good_json_passes() {
    let e = check_file("data/devices/0.0-15.json", b"{\n  \"devices\": [\n    1,\n").unwrap_err();
    assert!(e.contains("data/devices/0.0-15.json") && e.contains("damaged"), "{e}");
    assert!(check_file("project.json", b"{\n  \"text\": \"<<<<<<< is text in a value\"\n}\n").is_ok());
    assert!(check_file("x.json", b"\xff\xfe").is_err());
}

fn map(entries: &[(&str, &str)]) -> BTreeMap<String, String> {
    entries.iter().map(|(p, h)| (p.to_string(), h.to_string())).collect()
}

/// Hashes of both kinds; the SHA-256 ones in upper case, to tell them apart.
fn folded(entries: &[(&str, &str)]) -> Folded {
    let sha = entries.iter().map(|(p, h)| (*p, h.to_uppercase())).collect::<Vec<_>>();
    Folded { hashes: map(&sha.iter().map(|(p, h)| (*p, h.as_str())).collect::<Vec<_>>()), blake3: map(entries) }
}

#[test]
fn changed_files_are_those_that_differ_from_the_record() {
    let recorded = folded(&[("project.json", "a"), ("pages/1.json", "b"), ("pages/2.json", "c")]);
    let read = folded(&[("project.json", "a"), ("pages/1.json", "x"), ("pages/3.json", "d"), ("documents/x.pdf", "")]);
    assert_eq!(changed(Some(&recorded), &read), ["pages/1.json", "pages/2.json", "pages/3.json"]);
    assert!(changed(Some(&recorded), &recorded).is_empty());
    // Without a record nothing is known.
    assert!(changed(None, &read).is_empty());
    let json = hashes_json(&read);
    assert!(!json.contains("documents/") && json.contains("pages/3.json"));
    let back = serde_json::from_str::<Folded>(&json).unwrap();
    assert_eq!((back.hashes.len(), back.blake3.len()), (3, 3));
    assert_eq!(back.hashes["pages/1.json"], "X");
}

#[test]
fn a_record_of_a_build_before_blake3_is_compared_by_sha256() {
    // Such a build wrote only the SHA-256 hashes.
    let old = Folded { blake3: BTreeMap::new(), ..folded(&[("project.json", "a"), ("pages/1.json", "b")]) };
    let json = serde_json::to_string(&old).unwrap();
    assert!(!json.contains("blake3"), "{json}");
    let recorded: Folded = serde_json::from_str(&json).unwrap();
    let read = folded(&[("project.json", "a"), ("pages/1.json", "c")]);
    assert_eq!(changed(Some(&recorded), &read), ["pages/1.json"]);
    // A build before reads a record of this one by its SHA-256 hashes, which stay.
    #[derive(Deserialize)]
    struct Before {
        hashes: BTreeMap<String, String>,
    }
    let before: Before = serde_json::from_str(&hashes_json(&read)).unwrap();
    assert_eq!(before.hashes, read.hashes);
}

fn backup(generator: &str, archived: &str, keep_until: &str) -> archive::Manifest {
    archive::Manifest { generator: generator.into(), archived: archived.into(), keep_until: keep_until.into(), ..Default::default() }
}

#[test]
fn a_backup_is_due_once_a_day_and_kept_a_week_after_an_upgrade() {
    let ours = generator();
    assert_eq!(backup_due(None, "2026-12-05", &ours, false), Some(false));
    // Today's stays, yesterday's is replaced.
    assert_eq!(backup_due(Some(&backup(&ours, "2026-12-05", "")), "2026-12-05", &ours, false), None);
    assert_eq!(backup_due(Some(&backup(&ours, "2026-12-04", "")), "2026-12-05", &ours, false), Some(false));
    // Another version wrote it: the backup before the upgrade is taken and held.
    assert_eq!(backup_due(Some(&backup("OpenECraft 0.0.1", "2026-12-05", "")), "2026-12-05", &ours, false), Some(true));
    let held = backup(&ours, "2026-12-05", "2026-12-12");
    for day in ["2026-12-06", "2026-12-09", "2026-12-11"] {
        assert_eq!(backup_due(Some(&held), day, &ours, false), None, "{day}");
    }
    assert_eq!(backup_due(Some(&held), "2026-12-12", &ours, false), Some(false));
    // Held also when another version writes the folder within the week.
    assert_eq!(backup_due(Some(&backup("OpenECraft 0.0.1", "2026-12-05", "2026-12-12")), "2026-12-08", &ours, false), None);
}

#[test]
fn the_first_backup_of_a_folder_an_older_version_wrote_is_held() {
    let ours = generator();
    // No backup and no record of the hashes: written last by a version without them.
    assert_eq!(backup_due(None, "2026-12-05", &ours, true), Some(true));
    // A record without a backup (a new folder): an ordinary daily backup.
    assert_eq!(backup_due(None, "2026-12-05", &ours, false), Some(false));
}

#[test]
fn a_backup_dated_in_the_future_is_replaced() {
    let ours = generator();
    // A clock set a year ahead wrote it: the backup is taken today, not a year later.
    assert_eq!(backup_due(Some(&backup(&ours, "2027-12-06", "")), "2026-12-05", &ours, false), Some(false));
    assert_eq!(backup_due(Some(&backup(&ours, "2027-12-06", "2027-12-13")), "2026-12-05", &ours, false), Some(false));
}

#[test]
fn markers_alone_are_checked_without_parsing() {
    assert!(check_markers("pages/1.json", b"{ not json").is_ok());
    assert!(check_markers("pages/1.json", b"<<<<<<< HEAD\n{}\n=======\n{}\n>>>>>>> theirs\n").unwrap_err().contains("pages/1.json"));
}

#[test]
fn a_client_file_merged_as_text_names_the_clash_command() {
    let err = check_markers("data/clients/12.json", b"<<<<<<< HEAD\n{}\n=======\n{}\n>>>>>>> theirs\n").unwrap_err();
    assert!(err.contains("data/clients/12.json") && err.contains("resolve_client_clash") && !err.contains("--ours"), "{err}");
}

#[test]
fn the_record_of_borrowed_hashes_has_the_bytes_of_the_record() {
    let map = |pairs: &[(&str, &str)]| pairs.iter().map(|(p, h)| (p.to_string(), h.to_string())).collect::<BTreeMap<String, String>>();
    // The record as the owned hashes, those without a hash left out, write it.
    let owned = |f: &Folded| {
        let known = |m: &BTreeMap<String, String>| m.iter().filter(|(_, h)| !h.is_empty()).map(|(p, h)| (p.clone(), h.clone())).collect();
        serde_json::to_string_pretty(&Folded { hashes: known(&f.hashes), blake3: known(&f.blake3) }).unwrap() + "\n"
    };
    let folded = Folded { hashes: map(&[("pages/1.json", "aa"), ("documents/x.pdf", ""), ("project.json", "bb")]), blake3: map(&[("pages/1.json", "cc"), ("documents/x.pdf", ""), ("project.json", "dd")]) };
    assert_eq!(hashes_json_of(&folded.hashes, &folded.blake3), owned(&folded));
    assert_eq!(hashes_json(&folded), owned(&folded));
    // A record of a build before BLAKE3: no field of them.
    let before = Folded { blake3: BTreeMap::new(), ..folded.clone() };
    assert_eq!(hashes_json_of(&before.hashes, &before.blake3), owned(&before));
    assert!(!hashes_json(&before).contains("blake3"));
}

#[test]
fn the_record_written_as_it_comes_has_the_bytes_of_the_record_with_escapes_and_empty_maps() {
    let map = |pairs: &[(&str, &str)]| pairs.iter().map(|(p, h)| (p.to_string(), h.to_string())).collect::<BTreeMap<String, String>>();
    let owned = |f: &Folded| {
        let known = |m: &BTreeMap<String, String>| m.iter().filter(|(_, h)| !h.is_empty()).map(|(p, h)| (p.clone(), h.clone())).collect();
        serde_json::to_string_pretty(&Folded { hashes: known(&f.hashes), blake3: known(&f.blake3) }).unwrap() + "\n"
    };
    let odd = [("pages/\"quoted\".json", "a\\b"), ("data/tab\there.json", "\u{1}"), ("library/ü/ñ.json", "x"), ("pages/empty.json", "")];
    for folded in [
        Folded::default(),
        Folded { hashes: map(&[("a", "")]), blake3: map(&[("a", "")]) },
        Folded { hashes: map(&odd), blake3: BTreeMap::new() },
        Folded { hashes: BTreeMap::new(), blake3: map(&odd) },
        Folded { hashes: map(&odd), blake3: map(&odd) },
        Folded { hashes: map(&[("only", "")]), blake3: map(&[("only", "h")]) },
    ] {
        assert_eq!(hashes_json_of(&folded.hashes, &folded.blake3), owned(&folded), "{folded:?}");
    }
}
