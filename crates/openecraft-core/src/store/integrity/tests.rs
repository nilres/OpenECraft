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

/// [`hashes_json`] of `seen`.
fn json_of(seen: &Folded) -> String {
    let of = |hashes: &BTreeMap<String, String>| hashes.iter().map(|(p, h)| (p.clone(), h.clone())).collect::<Vec<_>>();
    let (hashes, blake3) = (of(&seen.hashes), of(&seen.blake3));
    fn borrowed(hashes: &[(String, String)]) -> BTreeMap<&str, &str> {
        hashes.iter().map(|(p, h)| (p.as_str(), h.as_str())).collect()
    }
    hashes_json(borrowed(&hashes), borrowed(&blake3))
}

#[test]
fn the_record_of_borrowed_hashes_has_the_bytes_of_the_record() {
    let none = Folded::default();
    let sha256_only = Folded { blake3: BTreeMap::new(), ..folded(&[("pages/\"1\".json", "a"), ("library/ü.json", "b")]) };
    for seen in [none, sha256_only, folded(&[("project.json", "a"), ("pages/1.json", "b")])] {
        assert_eq!(json_of(&seen), serde_json::to_string_pretty(&seen).unwrap() + "\n");
    }
}

#[test]
fn changed_files_are_those_that_differ_from_the_record() {
    let recorded = folded(&[("project.json", "a"), ("pages/1.json", "b"), ("pages/2.json", "c")]);
    let read = folded(&[("project.json", "a"), ("pages/1.json", "x"), ("pages/3.json", "d"), ("documents/x.pdf", "")]);
    assert_eq!(changed(Some(&recorded), &read), ["pages/1.json", "pages/2.json", "pages/3.json"]);
    assert!(changed(Some(&recorded), &recorded).is_empty());
    // Without a record nothing is known.
    assert!(changed(None, &read).is_empty());
    let json = json_of(&read);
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
    let before: Before = serde_json::from_str(&json_of(&read)).unwrap();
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
