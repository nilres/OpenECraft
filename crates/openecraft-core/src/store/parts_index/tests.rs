use super::*;
use crate::model::Project;
use crate::sample::demo_project;
use crate::store::{ProjectFolderStore, ProjectStore};
use std::path::PathBuf;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("openecraft-parts-index-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn part(number: &str, description: &str) -> Part {
    Part { number: number.into(), description: description.into(), manufacturer: "ACME".into(), ..Default::default() }
}

/// The demo with parts of its own, in a new folder; the manifest.
fn folder(name: &str) -> (PathBuf, Project) {
    let mut prj = demo_project();
    prj.parts.push(part("ACME.CB-16", "Quokka breaker 16 A"));
    prj.parts.push(part("ACME.Relay-24", "Wombat relay 24 V"));
    prj.parts.push(part("CON", "Reserved name"));
    let manifest = temp_dir(name).join("Plant.oecproj");
    ProjectFolderStore::create(&manifest, &prj).unwrap();
    let prj = ProjectFolderStore::open(&manifest).unwrap().load().unwrap().project;
    (manifest, prj)
}

fn index_of(manifest: &Path) -> (PartsIndex, Refresh) {
    ProjectFolderStore::open(manifest).unwrap().parts_index()
}

fn queries() -> Vec<PartQuery> {
    let q = |text: &str| PartQuery { q: Some(text.into()), ..Default::default() };
    vec![
        PartQuery::default(),
        q("acme"),
        q("QUOKKA 16"),
        q("wombat"),
        q("reserved"),
        q("no such part"),
        PartQuery { q: Some("acme".into()), manufacturer: Some("acme".into()), ..Default::default() },
    ]
}

/// The search of `prj` through `index` and without it, for every query.
fn assert_same_hits(index: &PartsIndex, prj: &Project) {
    let local = crate::parts::local_parts(Some(prj));
    let (own, others) = local.split_at(prj.parts.len());
    let all: Vec<Part> = local.iter().map(|p| (*p).clone()).collect();
    for query in queries() {
        assert_eq!(index.search(&query, &prj.parts, others, 0), query.search(&all, 0), "{:?}", query.q);
        assert_eq!(own.len(), prj.parts.len());
    }
}

fn numbers(index: &PartsIndex) -> Vec<&str> {
    let mut numbers: Vec<&str> = index.files.values().map(|e| e.number.as_str()).collect();
    numbers.sort();
    numbers
}

#[test]
fn deleting_the_index_and_reopening_rebuilds_it_and_a_search_returns_the_same_hits() {
    let (manifest, prj) = folder("rebuild");
    let file = manifest.parent().unwrap().join(FILE);
    let (index, refresh) = index_of(&manifest);
    assert!(refresh.rebuilt && refresh.written && file.is_file());
    assert_eq!(index.files.len(), prj.parts.len());
    assert_same_hits(&index, &prj);
    let before: Vec<SearchResult> = queries().iter().map(|q| index.search(q, &prj.parts, &[], 0)).collect();

    std::fs::remove_file(&file).unwrap();
    let prj = ProjectFolderStore::open(&manifest).unwrap().load().unwrap().project;
    let (again, refresh) = index_of(&manifest);
    assert!(refresh.rebuilt && refresh.written && file.is_file());
    assert_eq!(refresh.read, prj.parts.len());
    assert_eq!(numbers(&again), numbers(&index));
    assert_eq!(queries().iter().map(|q| again.search(q, &prj.parts, &[], 0)).collect::<Vec<_>>(), before);
    assert_same_hits(&again, &prj);
    let hit = again.search(&PartQuery { q: Some("quokka".into()), ..Default::default() }, &prj.parts, &[], 0);
    assert_eq!(hit.parts.iter().map(|p| p.number.as_str()).collect::<Vec<_>>(), ["ACME.CB-16"]);
}

#[test]
fn an_unchanged_folder_reads_no_part_file_again() {
    let (manifest, _) = folder("unchanged");
    index_of(&manifest);
    let (_, refresh) = index_of(&manifest);
    assert!(!refresh.rebuilt);
    assert_eq!(refresh.read, 0);
}

#[test]
fn a_damaged_or_old_index_is_rebuilt() {
    let (manifest, prj) = folder("damaged");
    let file = manifest.parent().unwrap().join(FILE);
    let (good, _) = index_of(&manifest);
    let old = String::from_utf8(std::fs::read(&file).unwrap()).unwrap().replace(&format!("\"version\":{VERSION}"), "\"version\":0");
    let other = String::from_utf8(std::fs::read(&file).unwrap()).unwrap().replace(FORMAT, "something.else");
    for bad in [b"{\"format\":".to_vec(), b"\x00\x01binary".to_vec(), Vec::new(), old.into_bytes(), other.into_bytes()] {
        std::fs::write(&file, &bad).unwrap();
        let (index, refresh) = index_of(&manifest);
        assert!(refresh.rebuilt && refresh.written);
        assert_eq!(numbers(&index), numbers(&good));
        assert_same_hits(&index, &prj);
        assert!(PartsIndex::decode(&std::fs::read(&file).unwrap()).is_some());
    }
}

#[test]
fn an_index_with_wrong_text_for_a_file_is_read_again_when_the_file_changes() {
    let (manifest, prj) = folder("changed");
    let file = manifest.parent().unwrap().join(FILE);
    let (mut index, _) = index_of(&manifest);
    // A stamp that no longer holds: the file is hashed, and the hash differs.
    let rel = index.files.iter().find(|(_, e)| e.number == "ACME.CB-16").map(|(rel, _)| rel.clone()).unwrap();
    let entry = index.files.get_mut(&rel).unwrap();
    entry.stamp.len += 1;
    entry.stamp.hash = "other".into();
    entry.text = "nothing".into();
    std::fs::write(&file, index.encode()).unwrap();
    let (index, refresh) = index_of(&manifest);
    assert_eq!(refresh.read, 1);
    assert!(index.files[&rel].text.contains("quokka breaker"));
    assert_same_hits(&index, &prj);
}

#[test]
fn an_edited_added_or_removed_part_updates_the_index() {
    let (manifest, mut prj) = folder("edits");
    index_of(&manifest);
    prj.parts.iter_mut().find(|p| p.number == "ACME.CB-16").unwrap().description = "Platypus protection switch".into();
    prj.parts.retain(|p| p.number != "ACME.Relay-24");
    prj.parts.push(part("ACME.PSU-5", "Numbat supply 5 A"));
    ProjectFolderStore::open(&manifest).unwrap().save(&prj).unwrap();
    let prj = ProjectFolderStore::open(&manifest).unwrap().load().unwrap().project;
    let (index, refresh) = index_of(&manifest);
    assert!(!refresh.rebuilt && refresh.written);
    assert_eq!(refresh.read, 2);
    let names = numbers(&index);
    assert!(names.contains(&"ACME.PSU-5") && !names.contains(&"ACME.Relay-24"));
    let search = |text: &str| index.search(&PartQuery { q: Some(text.into()), ..Default::default() }, &prj.parts, &[], 0).parts.into_iter().map(|p| p.number).collect::<Vec<_>>();
    assert_eq!(search("platypus protection"), ["ACME.CB-16"]);
    assert!(search("quokka").is_empty() && search("wombat").is_empty());
    assert_eq!(search("numbat"), ["ACME.PSU-5"]);
    assert_same_hits(&index, &prj);
}

#[test]
fn a_part_the_index_does_not_know_is_searched_all_the_same() {
    let (manifest, mut prj) = folder("unsaved");
    let (index, _) = index_of(&manifest);
    prj.parts.push(part("ACME.Unsaved-1", "Fresh quokka"));
    let query = PartQuery { q: Some("quokka".into()), ..Default::default() };
    let hits: Vec<String> = index.search(&query, &prj.parts, &[], 0).parts.into_iter().map(|p| p.number).collect();
    assert_eq!(hits, ["ACME.CB-16", "ACME.Unsaved-1"]);
    assert_same_hits(&index, &prj);
}

#[test]
fn the_filter_text_through_the_index_keeps_every_part_that_matches() {
    let (manifest, prj) = folder("filter");
    let (index, _) = index_of(&manifest);
    for text in ["", "acme", "Quokka 16", "CB-", "zz", "a\nb"] {
        let through: Vec<&str> = index.filter_text(text, &prj.parts).into_iter().filter(|p| p.matches_text(text)).map(|p| p.number.as_str()).collect();
        let plain: Vec<&str> = prj.parts.iter().filter(|p| p.matches_text(text)).map(|p| p.number.as_str()).collect();
        assert_eq!(through, plain, "{text:?}");
    }
    assert_eq!(index.filter_text("quokka breaker 16", &prj.parts).len(), 1);
}

#[test]
fn the_text_of_a_part_holds_a_word_exactly_when_the_part_matches_it() {
    let p = Part { number: "SIE.3RT".into(), type_number: "Ä-Typ".into(), description: "Schütz\nzweite Zeile".into(), ..Default::default() };
    let text = text(&p);
    for word in ["sie.3rt", "ä-typ", "schütz", "zeile", "3rt\nä"] {
        assert_eq!(!word.contains('\n') && text.contains(word), p.matches_text(word), "{word}");
    }
}
