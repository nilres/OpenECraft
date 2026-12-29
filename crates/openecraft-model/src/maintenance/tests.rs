use super::*;
use crate::issue::Severity;
use crate::model::revision::{Revision, Snapshot};
use crate::model::{Page, TextItem};
use std::sync::Arc;

/// A project with an unused part, structure identifier, dictionary entry, property
/// arrangement and unknown property row.
fn cluttered() -> Project {
    let mut prj = Project::default();
    prj.parts.push(crate::model::Part { number: "OLD-1".into(), ..Default::default() });
    prj.structures.define(Aspect::Location, "SPARE", "");
    prj.languages.dictionary.insert("Old text".into(), Default::default());
    prj.property_db.schemes.push(crate::model::props::Scheme { name: "Unused".into(), ..Default::default() });
    prj.property_rows.set(0, crate::model::properties::PropId(0xFFFF_0001), 0, Some(crate::model::prop_value::PropValue::Text("x".into())));
    prj
}

#[test]
fn compress_dry_run_changes_nothing_and_counts() {
    let prj = cluttered();
    let p = plan(&prj, &Opts::default());
    assert_eq!(p.remove.parts, ["OLD-1"]);
    assert_eq!(p.remove.structure, ["+SPARE"]);
    assert_eq!(p.remove.translations, ["Old text"]);
    assert_eq!(p.remove.schemes, ["Unused"]);
    assert_eq!(p.unknown, 1);
    assert_eq!(p.kept, Items::default());
    let only_parts = plan(&prj, &Opts { parts: true, structure: false, translations: false, schemes: false, unknown: false, ..Opts::default() });
    assert_eq!((only_parts.remove.parts.len(), only_parts.remove.structure.len(), only_parts.unknown), (1, 0, 0));
}

#[test]
fn compress_removes_unused_parts_structures_translations_schemes() {
    let mut prj = cluttered();
    let done = compress(&mut prj, &Opts::default());
    assert_eq!(done.remove.parts, ["OLD-1"]);
    assert!(prj.parts.is_empty() && prj.languages.dictionary.is_empty() && prj.property_db.schemes.is_empty());
    assert!(!structure::overview(&prj).iter().any(|u| u.id == "SPARE"));
    assert_eq!(properties::unknown_rows(&prj), 0);
    let again = plan(&prj, &Opts::default());
    assert_eq!((again.remove, again.unknown), (Items::default(), 0));
}

#[test]
fn compress_refuses_what_a_released_revision_needs() {
    let mut prj = cluttered();
    let mut page = Page::default();
    page.location = "SPARE".into();
    page.texts.push(TextItem { text: "Old text".into(), ..Default::default() });
    // A part only the revision names stays and is listed.
    page.texts.push(TextItem { text: "OLD-1".into(), ..Default::default() });
    prj.revisions.push(Revision { name: "A".into(), pages: Snapshot(Arc::new(vec![page].into())), ..Default::default() });
    let done = compress(&mut prj, &Opts::default());
    assert_eq!(done.kept.structure, ["+SPARE"]);
    assert_eq!(done.kept.translations, ["Old text"]);
    assert_eq!(done.kept.parts, ["OLD-1"]);
    assert!(done.remove.structure.is_empty() && done.remove.translations.is_empty() && done.remove.parts.is_empty());
    assert!(prj.parts.iter().any(|p| p.number == "OLD-1"));
    assert!(prj.languages.dictionary.contains_key("Old text"));
    assert!(structure::overview(&prj).iter().any(|u| u.id == "SPARE" && u.defined));
}

#[test]
fn resolved_state_drops_only_orphaned_accepted_messages() {
    let mut prj = Project::default();
    let issue = |check: &str, text: &str| {
        let mut i = Issue::plain(Severity::Warning, text.to_string(), None);
        i.check = check.into();
        i
    };
    let (live, gone, plugin, off) = (issue("wires", "open end"), issue("wires", "solved"), issue("plugin_check", "theirs"), issue("devices", "hidden"));
    for i in [&live, &gone, &plugin, &off] {
        crate::checks::accept(&mut prj, i, true, "", "", "");
    }
    prj.check_settings.levels.insert(off.code(), crate::model::checks::Level::Off);
    let ran = vec!["wires".to_string(), "devices".to_string()];
    let ids = resolved_state(&prj, std::slice::from_ref(&live), &ran);
    assert_eq!(ids, [gone.finding_key()]);
    assert_eq!(remove_resolved_state(&mut prj, &ids), 1);
    assert_eq!(prj.check_settings.accepted.len(), 3);
}

#[test]
fn compress_keeps_parts_an_used_assembly_names() {
    let mut prj = Project::default();
    let comp = |n: &str| crate::model::Part { number: n.into(), ..Default::default() };
    let asm = crate::model::Part { number: "ASM".into(), components: vec![openecraft_parts::Component { number: "C1".into(), quantity: 1.0, ..Default::default() }], ..Default::default() };
    let c1 = crate::model::Part { number: "C1".into(), accessories: vec!["ACC".into()], successor: "C2".into(), ..Default::default() };
    prj.parts.extend([asm, c1, comp("ACC"), comp("C2"), comp("OLD")]);
    prj.report_blocks.push(Default::default());
    prj.report_blocks[0].name = "ASM".into();
    assert_eq!(plan(&prj, &Opts::default()).remove.parts, ["OLD"]);
}

#[test]
fn compress_keeps_the_levels_above_a_used_identifier_and_those_of_page_templates() {
    let mut prj = Project::default();
    prj.structures.define(Aspect::Function, "A1", "Plant A");
    prj.structures.define(Aspect::Function, "A1.B", "");
    prj.structures.define(Aspect::Location, "T1", "");
    prj.structures.define(Aspect::Location, "SPARE", "");
    let mut pg = Page::default();
    pg.function = "A1.B".into();
    prj.pages.push(pg);
    prj.page_templates.push(Default::default());
    prj.page_templates[0].structure.location = "T1".into();
    assert_eq!(plan(&prj, &Opts::default()).remove.structure, ["+SPARE"]);
}

#[test]
fn compress_keeps_the_entries_with_placeholders_that_fit_a_text() {
    let mut prj = Project::default();
    let mut page = Page::default();
    page.texts.push(TextItem { text: "Motor 12".into(), ..Default::default() });
    prj.pages.push(page);
    for line in ["Motor %0", "Pump %0"] {
        prj.languages.dictionary.insert(line.into(), Default::default());
    }
    assert_eq!(plan(&prj, &Opts::default()).remove.translations, ["Pump %0"]);
}

#[test]
fn compress_leaves_the_texts_that_are_not_translated() {
    let mut prj = Project::default();
    prj.languages.add_keep("Siemens");
    compress(&mut prj, &Opts::default());
    assert!(prj.languages.keeps("Siemens"));
}

fn within(filter: &str) -> Opts {
    Opts { planning: true, within: Dt::filter(filter).unwrap(), ..Opts::default() }
}

/// Roadmap 3.23: a filter leaves everything outside it as it is, also what has no place in the structure.
#[test]
fn compress_within_a_structure_leaves_the_rest_as_it_is() {
    let mut prj = cluttered();
    for id in ["A1.OLD", "A10", "B1"] {
        prj.structures.define(Aspect::Function, id, "");
    }
    let unknown = crate::model::properties::PropId(0xFFFF_0001);
    let value = || Some(crate::model::prop_value::PropValue::Text("x".into()));
    for (id, function) in [(11, "A1"), (12, "B1")] {
        let mut page = Page::default();
        page.id = id;
        page.function = function.into();
        page.symbols.push(crate::model::SymbolInst { id: id + 10, ..Default::default() });
        prj.pages.push(page);
        prj.property_rows.set(id, unknown, 0, value());
        prj.property_rows.set(id + 10, unknown, 0, value());
    }
    for (tag, id) in [("=A1-K1", 31), ("=B1-K1", 32)] {
        prj.devices.insert(tag.into(), Default::default());
        prj.names.insert(tag.into(), id);
        prj.property_rows.set(id, unknown, 0, value());
    }
    let before = prj.clone();
    let done = compress(&mut prj, &within("=A1"));
    assert_eq!((done.remove.structure.clone(), done.unknown), (vec!["=A1.OLD".to_string()], 3), "page, symbol and device of =A1");
    assert_eq!((done.remove.parts.len(), done.remove.translations.len(), done.remove.schemes.len()), (0, 0, 0));
    let of = |prj: &Project, id: u64| prj.property_rows.unknown_of(|_| false, |o| o == id);
    assert_eq!([0, 11, 21, 31, 12, 22, 32].map(|id| of(&prj, id)), [1, 0, 0, 0, 1, 1, 1]);
    assert_eq!((&prj.pages, &prj.devices, &prj.parts, &prj.languages), (&before.pages, &before.devices, &before.parts, &before.languages));
    // An identifier lies in one aspect alone: a filter of two takes none.
    assert!(plan(&prj, &within("=B1+SPARE")).remove.structure.is_empty());
    assert_eq!(plan(&prj, &within("+SP*")).remove.structure, ["+SPARE"]);
}

#[test]
fn a_filter_that_is_no_structure_is_refused() {
    assert!(Dt::filter("  ").unwrap().is_none());
    assert_eq!(Dt::filter(" =A1 +CAB1 ").unwrap().unwrap().structure(), "=A1+CAB1");
    assert_eq!(Dt::filter("+CAB1=A1").unwrap().unwrap().structure(), "=A1+CAB1");
    for wrong in ["A1", "=", "=A1=B1", "CAB1+"] {
        assert!(Dt::filter(wrong).is_err(), "{wrong}");
    }
}

/// A project with the segments Plant/Area (=A1) and Plant/Idle, planned devices of every state and two devices.
fn planned() -> Project {
    use crate::model::preplanning::{PlannedDevice, PlanningKind, Segment};
    use crate::planning::hash;
    let mut prj = Project::default();
    for (tag, id) in [("=A1-M1", 1), ("=A1-M2", 2)] {
        prj.devices.insert(tag.into(), crate::model::DeviceData { description: "Pump".into(), ..Default::default() });
        prj.names.insert(tag.into(), id);
    }
    let device = |id: u64, tag: &str, refined: u64, parent: u64| PlannedDevice {
        id,
        tag: tag.into(),
        refined,
        parent,
        description: "Pump".into(),
        hash: [("description".to_string(), hash("Pump")), ("part".to_string(), hash(""))].into(),
        ..Default::default()
    };
    let segment = |id: u64, parent: u64, name: &str, function: &str| Segment { id, parent, name: name.into(), function: function.into(), ..Default::default() };
    let mut area = segment(101, 100, "Area", "A1");
    area.devices = vec![PlannedDevice { object: PlanningKind::Container, ..device(200, "-U1", 0, 0) }, device(201, "-M1", 1, 200), device(202, "-M2", 2, 0)];
    prj.preplanning.segments = vec![segment(100, 0, "Plant", ""), area, segment(102, 100, "Idle", "B1")];
    prj
}

#[test]
fn compress_removes_completed_planning_data_when_asked() {
    let mut prj = planned();
    assert!(plan(&prj, &Opts::default()).remove.planning.is_empty(), "not by default");
    let all = ["Plant/Area: =A1-U1", "Plant/Area: =A1-M1", "Plant/Area: =A1-M2", "Plant/Area"];
    assert_eq!(plan(&prj, &within("")).remove.planning, all);
    assert_eq!(plan(&prj, &within("=A1")).remove.planning, all);
    assert!(plan(&prj, &within("=B1")).remove.planning.is_empty());
    let (devices, names) = (prj.devices.clone(), prj.names.clone());
    compress(&mut prj, &within("=A1"));
    // An empty segment is planned as it is, and keeps the one above it.
    assert_eq!(prj.preplanning.segments.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Plant", "Idle"]);
    assert_eq!((prj.devices, prj.names), (devices, names), "the devices stay");
}

#[test]
fn compress_keeps_planning_data_that_is_still_open() {
    let listed = |change: &dyn Fn(&mut Project)| {
        let mut prj = planned();
        change(&mut prj);
        plan(&prj, &within("")).remove.planning
    };
    // Not refined, refined into a device that is gone, or changed since: it stays, with its container and segment.
    let changes: [fn(&mut crate::model::preplanning::PlannedDevice); 3] = [|d| d.refined = 0, |d| d.refined = 9, |d| d.description = "Main pump".into()];
    for change in changes {
        assert_eq!(listed(&|prj| change(&mut prj.preplanning.segments[1].devices[1])), ["Plant/Area: =A1-M2"]);
    }
    // Two containers in each other hold nothing that was completed.
    let circle = listed(&|prj| {
        let devices = &mut prj.preplanning.segments[1].devices;
        devices.truncate(1);
        devices[0].parent = 203;
        let other = crate::model::preplanning::PlannedDevice { id: 203, parent: 200, ..devices[0].clone() };
        devices.push(other);
    });
    assert!(circle.is_empty(), "{circle:?}");
}

/// A device whose location only describes it has no location in its tag: it lies where it is drawn or planned.
#[test]
fn compress_within_an_aspect_that_only_describes_finds_the_devices_there() {
    use crate::structure::schemes::{DeviceKind, Naming};
    let mut prj = planned();
    prj.preplanning.segments[1].location = "L1".into();
    prj.structures.device_schemes.entry(DeviceKind::General).or_default().set(Aspect::Location, Naming::Describing);
    let unknown = crate::model::properties::PropId(0xFFFF_0001);
    for (id, location, tag) in [(11, "L1", "=A1-M1"), (12, "L2", "=A1-M2")] {
        let mut page = Page::default();
        page.id = id;
        page.function = "A1".into();
        page.location = location.into();
        page.symbols.push(crate::model::SymbolInst { id: id + 10, tag: tag.into(), ..Default::default() });
        prj.pages.push(page);
    }
    for id in [1, 2] {
        prj.property_rows.set(id, unknown, 0, Some(crate::model::prop_value::PropValue::Text("x".into())));
    }
    assert!(plan(&prj, &within("+L2")).remove.planning.is_empty());
    let done = compress(&mut prj, &within("+L1"));
    assert_eq!(done.remove.planning, ["Plant/Area: =A1-U1", "Plant/Area: =A1-M1", "Plant/Area: =A1-M2", "Plant/Area"]);
    assert_eq!(done.unknown, 1, "the device drawn on the page of +L1");
    assert_eq!(prj.property_rows.unknown_of(|_| false, |o| o == 2), 1);
}

/// A function taken off its page keeps what it names (roadmap F04.12).
#[test]
fn compress_keeps_what_an_unplaced_function_uses() {
    let mut prj = cluttered();
    let scheme = prj.property_db.schemes[0].name.clone();
    prj.keep_unplaced(crate::model::SymbolInst { id: 5, tag: "+SPARE-K1".into(), function_text: "Old text".into(), scheme, ..Default::default() }, 0);
    let p = plan(&prj, &Opts::default());
    assert!(p.remove.structure.is_empty() && p.remove.translations.is_empty() && p.remove.schemes.is_empty(), "{p:?}");
}
