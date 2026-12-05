use super::*;
use crate::history::History;
use crate::model::{Project, SymbolInst};
use crate::sample;

fn examples() -> Vec<(&'static str, Project)> {
    sample::EXAMPLES.iter().map(|e| (e.key, (e.build)())).collect()
}

fn symbols(prj: &Project) -> impl Iterator<Item = &SymbolInst> {
    prj.pages.iter().flat_map(|pg| pg.symbols.iter())
}

/// The first tag shown by symbols that two or more symbols name (a device with several symbols).
fn shared_tag(prj: &Project) -> Option<String> {
    let mut count = std::collections::BTreeMap::<&str, usize>::new();
    for s in symbols(prj).filter(|s| !s.tag.is_empty() && prj.names.contains_key(s.tag.as_str())) {
        *count.entry(s.tag.as_str()).or_default() += 1;
    }
    count.into_iter().find(|(_, n)| *n > 1).map(|(t, _)| t.to_string())
}

#[test]
fn references_never_differ() {
    assert_eq!(DeviceRef(3), DeviceRef(0));
    assert_eq!(DeviceRef(3).id(), Some(3));
    assert_eq!(DeviceRef::default().id(), None);
}

#[test]
fn every_example_is_bound_after_building_and_after_reading() {
    for (key, prj) in examples() {
        assert!(prj.device_refs_agree(), "{key} built");
        let bound = symbols(&prj).filter(|s| s.device.id().is_some()).count();
        assert!(symbols(&prj).any(|s| !s.tag.is_empty()) == (bound > 0), "{key}: tags and ids");
        let back = Project::from_json(&prj.to_json()).unwrap();
        assert!(back.device_refs_agree(), "{key} read");
        assert_eq!(symbols(&back).filter(|s| s.device.id().is_some()).count(), bound, "{key} read");
        for s in symbols(&back).filter(|s| s.device.id().is_some()) {
            assert_eq!(back.names.get(s.tag.as_str()).copied(), s.device.id(), "{key} {}", s.tag);
        }
    }
}

#[test]
fn the_exchange_form_of_every_example_has_no_ids_and_is_unchanged() {
    for (key, prj) in examples() {
        let mut unbound = prj.clone();
        for pg in &mut unbound.pages {
            pg.symbols.iter_mut().for_each(|s| s.device = DeviceRef(0));
        }
        assert_eq!(prj.to_json(), unbound.to_json(), "{key}");
        assert_eq!(prj, unbound, "{key}: ids take no part in ==");
    }
}

#[test]
fn renaming_a_device_row_shows_the_new_tag_on_every_symbol_without_a_text_edit() {
    for (key, mut prj) in examples() {
        let Some(old) = shared_tag(&prj) else { continue };
        let id = prj.names[old.as_str()];
        let new = format!("{old}9");
        // Only the row of the device is renamed.
        prj.names.rename(&old, &new);
        assert!(!prj.device_refs_agree(), "{key}: the texts are behind the row");
        prj.refresh_device_tags();
        assert!(prj.device_refs_agree(), "{key}");
        let shown: Vec<_> = symbols(&prj).filter(|s| s.device.id() == Some(id)).collect();
        assert!(shown.len() > 1 && shown.iter().all(|s| s.tag == new), "{key}: {old}");
        assert!(symbols(&prj).all(|s| s.tag != old), "{key}: {old} is gone");
    }
}

#[test]
fn the_rename_of_a_device_moves_every_reference_and_keeps_the_agreement() {
    for (key, mut prj) in examples() {
        let Some(old) = shared_tag(&prj) else { continue };
        let id = prj.names[old.as_str()];
        let new = format!("{old}9");
        crate::ops::rename_device(&mut prj, &old, &new);
        assert!(prj.device_refs_agree(), "{key}");
        assert!(symbols(&prj).filter(|s| s.device.id() == Some(id)).all(|s| s.tag == new), "{key}");
        assert_eq!(prj.names.get(new.as_str()), Some(&id), "{key}");
    }
}

#[test]
fn entering_an_existing_tag_joins_that_device_and_a_new_one_gets_a_row() {
    let mut prj = sample::demo_project();
    let (a, b) = {
        let mut tags = prj.names.keys().cloned();
        (tags.next().unwrap(), tags.next().unwrap())
    };
    let (pg, i) = prj.pages.iter().enumerate().find_map(|(pg, p)| p.symbols.iter().position(|s| s.tag == a).map(|i| (pg, i))).unwrap();
    let id_b = prj.names[b.as_str()];
    prj.pages[pg].symbols[i].set_tag(b.clone());
    assert_eq!(prj.pages[pg].symbols[i].device.id(), None, "the setter leaves the symbol unbound");
    prj.sync_device_ids();
    assert_eq!(prj.pages[pg].symbols[i].device.id(), Some(id_b), "joined the device {b}");
    let rows = prj.names.len();
    prj.pages[pg].symbols[i].set_tag("-QNEW1");
    prj.sync_device_ids();
    let new = prj.pages[pg].symbols[i].device.id().unwrap();
    assert_eq!(prj.names["-QNEW1"], new);
    assert!(prj.names.len() <= rows + 1 && new != id_b);
    assert!(prj.device_refs_agree());
}

#[test]
fn a_text_that_bypassed_the_setter_is_repaired() {
    let mut prj = sample::demo_project();
    let tags: Vec<String> = prj.names.keys().take(2).cloned().collect();
    let s = prj.pages.iter_mut().flat_map(|p| p.symbols.iter_mut()).find(|s| s.tag == tags[0]).unwrap();
    s.tag = tags[1].clone();
    assert!(!prj.device_refs_agree());
    let done = crate::verify::repair(&mut prj);
    assert!(done.iter().any(|d| d == "Symbols bound to the device of their tag"), "{done:?}");
    assert!(prj.device_refs_agree());
}

#[test]
fn a_rename_to_a_tag_that_exists_merges_into_that_device() {
    let mut prj = sample::demo_project();
    let tags: Vec<String> = prj.names.keys().take(2).cloned().collect();
    let (from, to) = (&tags[0], &tags[1]);
    let into = prj.names[to.as_str()];
    crate::ops::rename_device(&mut prj, from, to);
    assert!(prj.device_refs_agree());
    assert!(symbols(&prj).filter(|s| s.tag == *to).all(|s| s.device.id() == Some(into)));
}

#[test]
fn a_symbol_copied_from_another_project_is_bound_to_the_device_of_its_tag_here() {
    let mut prj = sample::demo_project();
    let other = sample::example("self_holding_relay").unwrap();
    let mut s = symbols(&other).find(|s| !s.tag.is_empty() && other.names.contains_key(s.tag.as_str())).unwrap().clone();
    assert!(s.device.id().is_some());
    s.tag = "-QCOPY1".into();
    s.id = prj.new_id();
    prj.pages[0].symbols.push(s);
    prj.sync_device_ids();
    assert!(prj.device_refs_agree());
    let s = prj.pages[0].symbols.last().unwrap();
    assert!(s.device.id().is_some());
    assert_eq!(s.device.id(), prj.names.get("-QCOPY1").copied());
}

/// Text and id agree after every step of a random run: tag edits that join, create and
/// rename devices, whole-project replacement, undo and redo.
#[test]
fn id_and_text_agree_after_every_step_of_a_random_run() {
    let mut prj = sample::bench_project(6, 3);
    prj.sync_device_ids();
    let mut history = History::new(&prj);
    let mut seed = 99u64;
    let mut next = move || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) as usize
    };
    for step in 0..400 {
        match next() % 10 {
            0..=2 => {
                // A tag typed into a symbol: an existing device, or a new one.
                let tags: Vec<String> = prj.names.keys().cloned().collect();
                let pi = next() % prj.pages.len();
                if prj.pages[pi].symbols.is_empty() || tags.is_empty() {
                    continue;
                }
                let si = next() % prj.pages[pi].symbols.len();
                let tag = if next() % 2 == 0 { tags[next() % tags.len()].clone() } else { format!("-QR{step}") };
                prj.pages[pi].symbols[si].set_tag(tag);
                prj.sync_device_ids();
            }
            3 | 4 => {
                let tags: Vec<String> = prj.names.keys().cloned().collect();
                let old = tags[next() % tags.len()].clone();
                let new = if next() % 3 == 0 { tags[next() % tags.len()].clone() } else { format!("{old}x") };
                if crate::ops::rename_problem(&prj, &old, &new).is_none() {
                    // No sync after it: the operation itself keeps text and id in agreement.
                    crate::ops::rename_device(&mut prj, &old, &new);
                }
            }
            5 => {
                // A text that bypasses the setter: the project binds it again.
                let pi = next() % prj.pages.len();
                if let Some(s) = prj.pages[pi].symbols.first_mut() {
                    s.tag = format!("-QD{step}");
                }
                prj.sync_device_ids();
            }
            6 | 7 => history.undo(&mut prj),
            _ => history.redo(&mut prj),
        }
        assert!(prj.device_refs_agree(), "after step {step}");
        history.track(&prj, true);
    }
}

#[test]
fn a_rename_of_a_device_leaves_the_cable_symbols_with_the_same_tag_alone() {
    let mut prj = sample::demo_project();
    let old = shared_tag(&prj).unwrap();
    let id = prj.new_id();
    prj.cables.push(crate::model::Cable { id, tag: old.clone(), ..Default::default() });
    let mut cable_symbol = symbols(&prj).find(|s| s.tag == old).unwrap().clone();
    cable_symbol.id = prj.new_id();
    cable_symbol.values.insert("function.cable".into(), old.clone());
    prj.pages.iter_mut().find(|p| p.symbols.iter().any(|s| s.tag == old)).unwrap().symbols.push(cable_symbol.clone());
    prj.sync_device_ids();
    assert!(prj.device_refs_agree());
    let new = format!("{old}9");
    crate::ops::rename_device(&mut prj, &old, &new);
    assert!(prj.device_refs_agree());
    let shown = symbols(&prj).find(|s| s.id == cable_symbol.id).unwrap();
    assert_eq!((shown.tag.as_str(), shown.values["function.cable"].as_str()), (old.as_str(), old.as_str()));
    assert!(prj.cables.iter().any(|c| c.tag == old));
    assert!(symbols(&prj).filter(|s| s.id != cable_symbol.id && !s.is_cable_symbol()).all(|s| s.tag != old));
    assert!(symbols(&prj).any(|s| s.tag == new && s.device.id().is_some()));
}

#[test]
fn a_rename_of_a_device_binds_a_symbol_set_by_text_in_the_same_step() {
    let mut prj = sample::demo_project();
    let tags: Vec<String> = prj.names.keys().take(2).cloned().collect();
    let (pg, i) = prj.pages.iter().enumerate().find_map(|(pg, p)| p.symbols.iter().position(|s| s.tag == tags[1]).map(|i| (pg, i))).unwrap();
    // Set through the setter and renamed with no commit between: unbound while the row exists.
    prj.pages[pg].symbols[i].set_tag(tags[0].clone());
    crate::ops::rename_device(&mut prj, &tags[0], "-QZ9");
    assert!(prj.device_refs_agree());
    assert_eq!(prj.pages[pg].symbols[i].device.id(), prj.names.get("-QZ9").copied());
}

fn clip_of_other_project() -> (crate::ops::Clip, Project) {
    let other = sample::example("self_holding_relay").unwrap();
    let page = other.pages.iter().find(|p| p.symbols.iter().any(|s| !s.tag.is_empty())).unwrap();
    let all: std::collections::BTreeSet<u64> = crate::ops::all_ids(page).into_iter().collect();
    (crate::ops::copy(page, &all), other)
}

#[test]
fn a_paste_from_another_project_binds_to_the_devices_of_this_one() {
    let mut prj = sample::demo_project();
    let (clip, _) = clip_of_other_project();
    let before = prj.names.clone();
    let pasted = crate::ops::paste(&mut prj, 0, &clip, crate::geom::p(30.0, 30.0));
    prj.sync_device_ids();
    assert!(prj.device_refs_agree());
    let mine: Vec<_> = prj.pages[0].symbols.iter().filter(|s| pasted.contains(&s.id) && !s.tag.is_empty()).collect();
    assert!(!mine.is_empty());
    for s in mine {
        assert_eq!(s.device.id(), prj.names.get(s.tag.as_str()).copied(), "{}", s.tag);
        assert!(s.device.id().is_some());
    }
    // The devices this project had keep their ids.
    assert!(before.iter().all(|(t, id)| prj.names.get(t.as_str()) == Some(id)));
}

#[test]
fn a_macro_inserted_from_another_project_binds_to_the_devices_of_this_one() {
    let mut prj = sample::demo_project();
    let (_, other) = clip_of_other_project();
    let page = other.pages.iter().find(|p| p.symbols.iter().any(|s| !s.tag.is_empty())).unwrap();
    let m = crate::macros::from_page(page, "m");
    let at = crate::macros::insert_page(&mut prj, 0, &m, &Default::default());
    prj.sync_device_ids();
    assert!(prj.device_refs_agree());
    let bound = prj.pages[at].symbols.iter().filter(|s| !s.tag.is_empty()).all(|s| s.device.id() == prj.names.get(s.tag.as_str()).copied() && s.device.id().is_some());
    assert!(bound);
}

#[test]
fn the_netlist_after_a_rename_equals_one_of_a_project_built_again() {
    for (key, mut prj) in examples() {
        let Some(old) = shared_tag(&prj) else { continue };
        crate::ops::rename_device(&mut prj, &old, &format!("{old}9"));
        let again = Project::from_json(&prj.to_json()).unwrap();
        let (a, b) = (crate::netlist::Netlist::build(&prj, true), crate::netlist::Netlist::build(&again, true));
        assert_eq!(format!("{:?}", a.nets), format!("{:?}", b.nets), "{key}");
        assert!(again.device_refs_agree(), "{key}");
    }
}

#[test]
fn a_snapshot_keeps_its_texts_when_the_project_renames_a_device() {
    let mut prj = sample::demo_project();
    let old = shared_tag(&prj).unwrap();
    let mut history = History::new(&prj);
    let snapshot = prj.clone();
    crate::ops::rename_device(&mut prj, &old, &format!("{old}9"));
    assert!(symbols(&snapshot).any(|s| s.tag == old) && symbols(&snapshot).all(|s| s.tag != format!("{old}9")));
    assert!(snapshot.device_refs_agree());
    history.track(&prj, true);
    assert!(history.committed().device_refs_agree());
    assert!(symbols(history.committed()).all(|s| s.tag != old));
    history.undo(&mut prj);
    assert!(prj.device_refs_agree());
    assert!(symbols(&prj).any(|s| s.tag == old));
}
