#![allow(unused_imports)]
use openecraft_core::names::*;
// uses of the module
use openecraft_core::issue::{Issue, Severity};
use openecraft_core::model::names::{lost_rows, Kind, ObjectName, Stored, Texts};
use openecraft_core::model::structure::{Aspect, Dt, Structures};
use openecraft_core::model::structure_refs::Rows;
use openecraft_core::model::Project;
use openecraft_core::structure::segments::structure_prefix;
use std::collections::HashMap;
use openecraft_core::sample;

const FIXTURES: [&str; 8] = [
    include_str!("../../../../openecraft-core/src/archive/fixtures/format0.oec"),
    include_str!("../../../../openecraft-core/src/archive/fixtures/format1.oec"),
    include_str!("../../../../openecraft-core/src/archive/fixtures/format2.oec"),
    include_str!("../../../../openecraft-core/src/archive/fixtures/format3.oec"),
    include_str!("../../../../openecraft-core/src/archive/fixtures/format4.oec"),
    include_str!("../../../../openecraft-core/src/archive/fixtures/format5.oec"),
    include_str!("../../../../openecraft-core/src/archive/fixtures/format6.oec"),
    include_str!("../../../../openecraft-core/src/archive/fixtures/format7.oec"),
];

/// Every tag of devices, cables and harnesses with its id, as the texts hold them.
fn texts(prj: &Project) -> Vec<(Kind, u64, String)> {
    let mut v: Vec<(Kind, u64, String)> = prj.names.iter().map(|(t, id)| (Kind::Device, *id, t.clone())).collect();
    v.extend(prj.cables.iter().filter(|c| !c.tag.is_empty()).map(|c| (Kind::Cable, c.id, c.tag.clone())));
    v.extend(prj.harnesses.iter().filter(|h| !h.tag.is_empty()).map(|h| (Kind::Harness, h.id, h.tag.clone())));
    v.sort_by_key(|(k, id, _)| (*id, *k));
    v
}

/// The tags the rows write.
fn written(prj: &Project) -> Vec<(Kind, u64, String)> {
    let t = Texts::of(&prj.structures);
    prj.names().into_iter().map(|n| (n.kind, n.id, n.tag(&t))).collect()
}

fn complete(mut prj: Project) -> Project {
    prj.sync_device_ids();
    prj
}

#[test]
fn the_tag_written_from_each_row_equals_the_text_for_every_example() {
    for e in sample::EXAMPLES.iter() {
        let prj = complete((e.build)());
        assert!(!prj.names().is_empty(), "{}", e.key);
        assert_eq!(written(&prj), texts(&prj), "{}", e.key);
        assert!(prj.irregular_tags().is_empty(), "{}: {:?}", e.key, prj.irregular_tags());
    }
    let demo = complete(sample::demo_project());
    assert_eq!(written(&demo), texts(&demo));
}

#[test]
fn the_tag_written_from_each_row_equals_the_text_for_every_file_format() {
    for (from, text) in FIXTURES.iter().enumerate() {
        let (prj, _) = openecraft_core::archive::convert(text).unwrap();
        assert_eq!(written(&prj), texts(&prj), "format {from}");
        // Written and read again: the devices keep their tags and ids.
        let back = Project::from_json(&prj.to_json()).unwrap();
        assert_eq!(back.names, prj.names, "format {from}");
    }
}

#[test]
fn the_names_are_the_store_form_the_exchange_form_keeps_the_ids_by_tag() {
    let prj = complete(sample::demo_project());
    let stored: serde_json::Value = serde_json::from_str(&prj.to_json()).unwrap();
    assert!(stored.get("device_ids").is_none());
    let rows = stored["names"].as_array().unwrap();
    assert_eq!(rows.len(), prj.names().len());
    assert!(rows.iter().any(|r| r["name"].as_str().is_some_and(|n| n.starts_with('-'))));
    let exchange: serde_json::Value = serde_json::to_value(&prj).unwrap();
    assert!(exchange.get("names").is_none());
    assert_eq!(exchange["device_ids"].as_object().unwrap().len(), prj.names.len());
    // Both forms are read.
    let back: Project = serde_json::from_value(exchange).unwrap();
    assert_eq!(back.names, prj.names);
    assert_eq!(Project::from_json(&prj.to_json()).unwrap().names, prj.names);
}

#[test]
fn a_rename_of_a_level_changes_a_row_not_a_name() {
    let mut prj = sample::EXAMPLES.iter().map(|e| complete((e.build)())).find(|p| p.names().iter().any(|n| !n.structure.is_empty())).expect("an example with structured tags");
    let used = prj.names().into_iter().find_map(|n| n.structure.first().copied()).unwrap();
    let (aspect, level) = prj.structures.segments.iter().find(|s| s.id == used).map(|s| (s.aspect, s.identifier.clone())).unwrap();
    let before = prj.names();
    openecraft_core::ops::rename_level(&mut prj, aspect, &level, "ZZ9").unwrap();
    prj.sync_device_ids();
    assert_eq!(written(&prj), texts(&prj));
    assert!(written(&prj).iter().any(|(_, _, t)| t.contains("ZZ9")));
    let after = prj.names();
    assert_eq!(before.iter().map(|n| (n.id, &n.structure, &n.name)).collect::<Vec<_>>(), after.iter().map(|n| (n.id, &n.structure, &n.name)).collect::<Vec<_>>());
}

/// A small generator: the pieces of tags, regular and not.
fn random_tags(n: usize) -> Vec<String> {
    let mut seed = 0x9E37_79B9_7F4A_7C15u64;
    let mut next = move |m: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % m as u64) as usize
    };
    let signs = ["==", "=", "++", "+", "#", ""];
    let levels = ["A1", "A1.P2", "B7", "CAB1", "S 1", "x", "", "-", "1.2.3"];
    let names = ["-K1", "-U1-K2", "K3", "-", "-Q 4", "", "-K1+X", "-W1"];
    (0..n)
        .map(|_| {
            let mut tag = String::new();
            for _ in 0..next(4) {
                tag += signs[next(signs.len())];
                tag += levels[next(levels.len())];
            }
            tag += names[next(names.len())];
            if next(8) == 0 {
                tag = format!(" {tag} ");
            }
            tag
        })
        .collect()
}

#[test]
fn the_tag_written_from_each_row_equals_the_text_for_random_tags() {
    let mut prj = Project::default();
    for (i, tag) in random_tags(3000).into_iter().filter(|t| !t.is_empty()).enumerate() {
        prj.names.insert(tag.clone(), 1000 + i as u64);
        prj.devices.insert(tag, Default::default());
    }
    prj.sync_device_ids();
    assert!(prj.names().iter().any(ObjectName::is_irregular) && prj.names().iter().any(|n| !n.is_irregular()));
    assert_eq!(written(&prj), texts(&prj));
    let back = Project::from_json(&prj.to_json()).unwrap();
    assert_eq!(back.names.keys().collect::<Vec<_>>(), prj.names.keys().collect::<Vec<_>>());
    // What is regular is rebuilt from rows and the own part; the rest is kept verbatim.
    for n in prj.names() {
        let tag = n.tag(&Texts::of(&prj.structures));
        assert_eq!(n.is_irregular(), Dt::parse(&tag).tag() != tag || tag != tag.trim(), "{tag:?}");
    }
}

#[test]
fn irregular_tags_are_kept_as_written_and_listed() {
    let mut prj = complete(sample::demo_project());
    for (i, tag) in ["=A1=B2-K1", "+L=F-K2", "=A1-K3 "].into_iter().enumerate() {
        prj.names.insert(tag.into(), 5000 + i as u64);
        prj.devices.insert(tag.into(), Default::default());
    }
    prj.sync_device_ids();
    let listed: Vec<String> = prj.irregular_tags().into_iter().map(|(_, t)| t).collect();
    assert_eq!(listed, ["+L=F-K2", "=A1-K3 ", "=A1=B2-K1"]);
    assert_eq!(written(&prj), texts(&prj));
    let back = Project::from_json(&prj.to_json()).unwrap();
    assert!(["=A1=B2-K1", "+L=F-K2", "=A1-K3 "].iter().all(|t| back.names.contains_key(*t)));
    assert_eq!(problems(&prj).len(), 3);
}

#[test]
fn two_sides_that_rename_or_add_devices_merge_into_one_name_table() {
    use openecraft_core::collab::{merge, Owned};
    let base = complete(sample::demo_project());
    let tag = base.names.keys().next().cloned().unwrap();
    let mut theirs = base.clone();
    theirs.devices.insert("-T1".into(), Default::default());
    let mut mine = base.clone();
    openecraft_core::ops::rename_device(&mut mine, &tag, "-M99");
    mine.devices.insert("-M2".into(), Default::default());
    let out = merge(&theirs, &mine, &Owned { project: true, pages: Default::default() });
    let out = complete(out);
    assert_eq!(written(&out), texts(&out));
    assert!(out.names.contains_key("-M99") && out.names.contains_key("-M2"));
    let mut ids: Vec<u64> = out.names().iter().map(|n| n.id).collect();
    let n = ids.len();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), n, "one id per name");
}

/// A project whose devices `=B1-K1` and `=B2-K1` have an id and `=B1-K1` a value; the files of it without the structure rows of the texts `lose`.
fn files_without_rows(lose: &[&str]) -> (Project, std::collections::BTreeMap<String, Vec<u8>>, u64) {
    use openecraft_core::properties::{self, DataType, Object, ObjectClass, PropDef};
    let mut prj = complete(sample::demo_project());
    for tag in ["=B1-K1", "=B2-K1"] {
        prj.devices.insert(tag.into(), Default::default());
    }
    for level in ["B1", "B2"] {
        prj.structures.define(Aspect::Function, level, "Level");
    }
    prj.sync_device_ids();
    assert!(prj.irregular_tags().is_empty(), "the tags are built from rows");
    let d = PropDef { key: "user.note".into(), name: "Note".into(), class: ObjectClass::Device, ty: DataType::Text, ..Default::default() };
    properties::define(&mut prj, d).unwrap();
    properties::set(&mut prj, &Object::Device("=B1-K1".into()), "user.note", "kept").unwrap();
    let mut files = openecraft_core::storage::split(&prj).unwrap();
    let mut v: serde_json::Value = serde_json::from_slice(&files["data/structures.json"]).unwrap();
    v["segments"].as_array_mut().unwrap().retain(|r| !lose.contains(&r["text"].as_str().unwrap_or("")));
    files.insert("data/structures.json".into(), format!("{v}\n").into_bytes());
    let id = prj.names["=B1-K1"];
    (prj, files, id)
}

#[test]
fn a_device_name_of_a_merge_that_lost_its_row_keeps_its_id_and_values() {
    let (prj, files, id) = files_without_rows(&["B1"]);
    let (back, _) = openecraft_core::storage::join(&files).unwrap();
    let old = prj.structures.segments.iter().find(|s| s.identifier == "B1").unwrap().id;
    assert!(back.structures.segments.iter().all(|s| s.id != old), "the row is lost");
    // The files name the device by its id alone (its row of the table by device too, layout 9): it keeps the
    // id and its row under the stand-in text of the missing row, which `verify` lists.
    let tag = back.names.tag_of(id).expect("the device keeps its id").to_string();
    assert!(tag.ends_with("-K1") && tag.contains(&openecraft_core::model::structure_refs::missing_row_text(old)), "{tag}");
    assert_eq!(back.devices.id_of(tag.as_str()), Some(id), "its row stays with the id");
    assert_eq!(back.names["=B2-K1"], prj.names["=B2-K1"]);
    assert_eq!(back.property_rows.len(), prj.property_rows.len(), "the values stay with the id");
}

#[test]
fn a_lost_row_with_several_devices_of_the_name_keeps_the_ids_and_verify_lists_it() {
    let (prj, files, id) = files_without_rows(&["B1", "B2"]);
    let (back, _) = openecraft_core::storage::join(&files).unwrap();
    assert!(back.names.values().any(|i| *i == id), "the id is not dropped");
    assert_eq!(back.property_rows.len(), prj.property_rows.len(), "the values stay");
    let an = openecraft_core::analysis::Analysis::build(&back);
    let findings = openecraft_core::verify::verify_with(&back, &an).findings;
    assert!(findings.iter().any(|f| f.message.contains("A device name names row")), "{findings:?}");
    let again = Project::from_json(&back.to_json()).unwrap();
    assert!(again.names.values().any(|i| *i == id));
}

#[test]
fn the_rows_a_tag_names_that_the_file_lacks() {
    assert_eq!(lost_rows("=?12+?7-K1"), vec![7, 12]);
    assert!(lost_rows("=A1-K1").is_empty() && lost_rows("-K?").is_empty());
}

#[test]
fn equal_names_with_two_ids_are_joined_to_the_lower_id() {
    let mut prj = Project::default();
    let row = |id| ObjectName { id, name: "-K1".into(), ..Default::default() };
    prj.stored_names = Stored(vec![row(9), row(5)]);
    prj.resolve_names();
    assert_eq!(prj.names.len(), 1);
    assert_eq!(prj.names["-K1"], 5);
    assert_eq!(prj.names.tag_of(5), Some("-K1"));
    assert_eq!(prj.names.tag_of(9), None, "no row is left for the id that went");
}
