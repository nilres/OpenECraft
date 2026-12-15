//! Further placements of a function (roadmap 2.19 PR 2): one function, drawn twice.

use openecraft_analysis::{builtin_analysis, page_svg};
use openecraft_core::geom::p;
use openecraft_core::index::query::IndexDb;
use openecraft_core::index::Index;
use openecraft_core::model::*;
use openecraft_core::netlist::queries::NetQueries;
use openecraft_core::netlist::Netlist;
use openecraft_core::{compare, ops, placements, subproject, transfer, verify};
use openecraft_core::properties::{self, Object, ObjectClass, PropDef};
use std::collections::BTreeSet;

const FUNCTION: u64 = 100;
const PLACEMENT: u64 = 200;

fn symbol(id: u64, sym: &str, tag: &str) -> SymbolInst {
    let def = openecraft_core::symbols::builtin(sym).unwrap();
    let mut s = SymbolInst { id, sym: sym.into(), pos: p(100.0, 100.0), pins: def.pins.iter().map(|x| x.label.to_string()).collect(), ..Default::default() };
    s.set_tag(tag);
    s
}

/// The breaker -Q1 on a schematic page and its placement `sym` on a page of `kind`.
fn project(sym: &str, kind: PageKind) -> Project {
    let mut prj = Project { pages: vec![Page::new(1, "1", "Schematic", PageKind::Schematic), Page::new(2, "2", "Feeder", kind)], next_id: 1000, ..Default::default() };
    prj.pages[0].symbols.push(SymbolInst { function_text: "Feed pump".into(), ..symbol(FUNCTION, "cb3", "-Q1") });
    prj.pages[1].symbols.push(SymbolInst { function: FUNCTION, ..symbol(PLACEMENT, sym, "-Q1") });
    prj
}

fn set(prj: &mut Project, id: u64, key: &str, value: &str) -> Result<(), String> {
    properties::set(prj, &Object::Function(id), key, value)
}

#[test]
fn a_single_line_placement_shows_the_text_of_its_function_and_follows_it() {
    let mut prj = project("sl_cb", PageKind::Schematic);
    let shown = |prj: &Project, text: &str| [0, 1].map(|page| page_svg(prj, page).contains(text));
    assert_eq!(shown(&prj, "Feed pump"), [true, true]);
    for (id, text) in [(FUNCTION, "Cooling pump"), (PLACEMENT, "Fire pump")] {
        set(&mut prj, id, "function.function_text", text).unwrap();
        assert_eq!(shown(&prj, text), [true, true], "{text}: both drawings change");
        assert_eq!(prj.pages[1].symbols[0].function_text, "", "the placement stores no text");
    }
}

#[test]
fn values_of_a_placement_are_those_of_its_function() {
    let mut prj = project("sl_cb", PageKind::Schematic);
    properties::define(&mut prj, PropDef { key: "user.note".into(), name: "Note".into(), class: ObjectClass::Function, ..PropDef::default() }).unwrap();
    let get = |prj: &Project, id: u64, key: &str| properties::get(prj, &Object::Function(id), key);
    set(&mut prj, PLACEMENT, "user.note", "checked").unwrap();
    assert_eq!((get(&prj, FUNCTION, "user.note"), get(&prj, PLACEMENT, "user.note")), ("checked".into(), "checked".into()));
    // Where and how it is drawn is its own.
    assert_eq!((get(&prj, PLACEMENT, "function.symbol_key"), get(&prj, PLACEMENT, "function.page")), ("sl_cb".into(), "2".into()));
    assert_eq!(get(&prj, PLACEMENT, "function.definition"), get(&prj, FUNCTION, "function.definition"));
    openecraft_core::functions::assign(&mut prj, PLACEMENT, "fn.generic").unwrap();
    assert_eq!((prj.pages[0].symbols[0].function_def.as_str(), prj.pages[1].symbols[0].function_def.as_str()), ("fn.generic", ""));
}

#[test]
fn an_edit_through_a_placement_of_a_released_function_is_refused() {
    let mut prj = project("sl_cb", PageKind::Schematic);
    prj.pages[0].locked = true;
    assert!(set(&mut prj, PLACEMENT, "function.function_text", "Other").is_err());
    assert!(openecraft_core::functions::assign(&mut prj, PLACEMENT, "fn.generic").is_err());
    assert_eq!(prj.pages[0].symbols[0].function_text, "Feed pump");
    prj.pages[1].symbols[0].function = 999;
    assert!(set(&mut prj, PLACEMENT, "function.function_text", "Other").is_err(), "a missing function takes no text");
    assert_eq!(prj.pages[1].symbols[0].function_text, "");
}

/// A placement drawn with a multi-line symbol still is one: the symbol does not decide.
#[test]
fn both_indexes_file_a_placement_as_overview() {
    for kind in [PageKind::Schematic, PageKind::Overview] {
        for sym in ["sl_cb", "cb3"] {
            let prj = project(sym, kind);
            let idx = Index::build(&prj);
            let ids = |l: &[openecraft_core::index::Loc]| l.iter().map(|l| l.sym_id).collect::<Vec<_>>();
            let dev = &idx.devices["-Q1"];
            assert_eq!((ids(&dev.mains), ids(&dev.overviews)), (vec![FUNCTION], vec![PLACEMENT]), "{sym}");
            assert_eq!(idx, IndexDb::default().build(&prj), "{sym}");
        }
    }
}

#[test]
fn a_placement_joins_no_nets() {
    let mut prj = project("cb3", PageKind::Schematic);
    let def = openecraft_core::symbols::builtin("cb3").unwrap();
    for (id, page) in (300..).zip(prj.pages.iter_mut().take(2)) {
        let s = page.symbols[0].clone();
        let a = def.pin_world(0, s.pos, s.rot, s.mirror);
        page.wires.push(Wire { id, a, b: a + p(0.0, -20.0), ..Default::default() });
    }
    let mut q = NetQueries::default();
    q.sync(&prj);
    for (what, nl) in [("build", Netlist::build(&prj, true)), ("queries", q.netlists(&prj).0)] {
        let on = |id: u64| nl.pin_net.keys().any(|(s, _)| *s == id);
        assert_eq!((on(FUNCTION), on(PLACEMENT)), (true, false), "{what}");
        assert!(!nl.unconnected.iter().any(|(_, s, _)| *s == PLACEMENT), "{what}: no open connection points");
    }
}

#[test]
fn lists_name_a_function_once() {
    let prj = project("cb3", PageKind::Schematic);
    assert_eq!(openecraft_core::parts::placed_kinds(&prj)["-Q1"].len(), 1);
    assert_eq!(openecraft_core::functions::usage(&prj).values().sum::<usize>(), 1);
    let query = openecraft_core::search::Query { text: "Feed pump".into(), ..Default::default() };
    assert_eq!(openecraft_core::search::find(&prj, &query).len(), 1);
    // A second drawing adds no finding the function alone does not have.
    let mut alone = prj.clone();
    alone.pages[1].symbols.clear();
    let issues = |prj: &Project| builtin_analysis(prj).issues.iter().map(|i| i.message()).collect::<Vec<_>>();
    assert_eq!(issues(&prj), issues(&alone));
}

#[test]
fn synchronize_leaves_placements_alone() {
    let mut prj = project("sl_cb", PageKind::Schematic);
    assert_eq!(openecraft_core::singleline::synchronize(&mut prj), 0);
    assert_eq!(prj.pages[1].symbols[0].function_text, "");
}

#[test]
fn a_link_takes_the_function_of_the_same_device_only() {
    let project = || {
        let mut prj = project("sl_cb", PageKind::Schematic);
        prj.pages[1].symbols[0].function = 0;
        prj
    };
    let mut prj = project();
    assert_eq!(placements::link(&mut prj, PLACEMENT, FUNCTION), Ok(()));
    assert_eq!(prj.function_id(PLACEMENT), Ok(FUNCTION));
    // Detached, it keeps what it showed.
    assert_eq!(placements::link(&mut prj, PLACEMENT, 0), Ok(()));
    assert_eq!((prj.pages[1].symbols[0].function, prj.pages[1].symbols[0].function_text.as_str()), (0, "Feed pump"));
    // The text of the symbol goes to a function without one.
    let mut prj = project();
    prj.pages[0].symbols[0].function_text.clear();
    prj.pages[1].symbols[0].function_text = "Own".into();
    assert_eq!(placements::link(&mut prj, PLACEMENT, FUNCTION), Ok(()));
    assert_eq!((prj.pages[0].symbols[0].function_text.as_str(), prj.pages[1].symbols[0].function_text.as_str()), ("Own", ""));

    type Change = fn(&mut Project);
    let refused: [(&str, Change); 6] = [
        ("another device", |p| p.pages[0].symbols[0].set_tag("-Q2")),
        ("a multi-line symbol", |p| p.pages[1].symbols[0].sym = "cb3".into()),
        ("two texts", |p| p.pages[1].symbols[0].function_text = "Own".into()),
        ("a released page", |p| p.pages[0].locked = true),
        ("a second single-line placement", |p| p.pages[1].symbols.push(SymbolInst { function: FUNCTION, ..symbol(201, "sl_cb", "-Q1") })),
        ("a placement as function", |p| p.pages[0].symbols[0].function = 50),
    ];
    for (name, change) in refused {
        let mut prj = project();
        change(&mut prj);
        let before = prj.clone();
        assert!(placements::link(&mut prj, PLACEMENT, FUNCTION).is_err(), "{name}");
        assert_eq!(prj, before, "{name}: nothing changed");
    }
}

/// The function and its placement on one page, the placement first.
fn one_page() -> Project {
    let mut prj = project("sl_cb", PageKind::Schematic);
    let mut s = prj.pages[1].symbols.remove(0);
    s.pos = p(200.0, 100.0);
    prj.pages[0].symbols.insert(0, s);
    prj
}

#[test]
fn paste_links_a_placement_that_comes_before_its_function() {
    let mut prj = one_page();
    let clip = ops::copy_with_data(&prj, 0, &BTreeSet::from([FUNCTION, PLACEMENT]));
    ops::paste(&mut prj, 1, &clip, p(100.0, 100.0));
    let (s, f) = (&prj.pages[1].symbols[0], &prj.pages[1].symbols[1]);
    assert_eq!((s.function, s.tag.as_str(), s.label.as_str()), (f.id, f.tag.as_str(), ""));
    assert_ne!(f.tag, "-Q1", "the copy is a device of its own");
    assert_eq!(prj.function_of(s).function_text, "Feed pump");
}

#[test]
fn a_placement_copied_alone_takes_the_data_along() {
    let mut prj = one_page();
    let clip = ops::copy_with_data(&prj, 0, &BTreeSet::from([PLACEMENT]));
    ops::paste(&mut prj, 1, &clip, p(100.0, 100.0));
    let s = &prj.pages[1].symbols[0];
    assert_eq!((s.function, s.function_text.as_str()), (0, "Feed pump"));
    let copied = transfer::duplicate_pages(&mut prj, &[0], None).unwrap();
    assert_eq!(copied.pages.len(), 1);
}

#[test]
fn links_follow_the_new_ids_of_copied_pages() {
    for (chosen, linked) in [(vec![1, 0], true), (vec![1], false)] {
        let mut prj = project("sl_cb", PageKind::Schematic);
        let copied = transfer::duplicate_pages(&mut prj, &chosen, None).unwrap();
        let on = |i: usize| &prj.pages.iter().find(|pg| pg.id == copied.pages[i]).unwrap().symbols[0];
        let s = on(0);
        assert_eq!(prj.function_of(s).function_text, "Feed pump");
        assert_eq!(s.function, if linked { on(1).id } else { 0 });
        assert!(placements::faults(&prj).is_empty());
    }
    // A subproject whose ids are in use, and a page taken from another project.
    let mut prj = project("sl_cb", PageKind::Schematic);
    let mut sub = subproject::extract(&mut prj, "Feeder", "", &[1, 2], "").unwrap();
    prj.pages.push(Page { texts: vec![TextItem { id: FUNCTION, text: "taken".into(), ..Default::default() }], ..Page::new(50, "9", "", PageKind::Schematic) });
    sub.pages[0].texts.clear();
    subproject::insert(&mut prj, &sub, "").unwrap();
    let find = |prj: &Project, id: u64| prj.pages.iter().flat_map(|pg| pg.symbols.clone()).find(|s| s.id == id);
    let s = find(&prj, PLACEMENT).unwrap();
    assert_ne!(s.function, FUNCTION);
    assert_eq!(find(&prj, s.function).unwrap().function_text, "Feed pump");

    let mut to = Project { pages: vec![Page { texts: vec![TextItem { id: FUNCTION, ..Default::default() }], ..Page::new(50, "9", "", PageKind::Schematic) }], next_id: 60, ..Default::default() };
    compare::take(&mut to, &one_page(), &compare::Item::Page(1));
    let s = to.pages.iter().flat_map(|pg| &pg.symbols).find(|s| s.is_placement()).unwrap();
    assert_ne!(s.function, FUNCTION);
    assert_eq!(to.function_of(s).function_text, "Feed pump");
}

#[test]
fn verify_finds_and_repairs_broken_links() {
    type Change = fn(&mut Project);
    let cases: [(&str, Change, &str, Option<u64>); 5] = [
        ("missing", |p| p.pages[1].symbols[0].function = 999, "not in the project", Some(0)),
        ("chain", |p| p.pages[1].symbols.push(SymbolInst { function: PLACEMENT, ..symbol(201, "sl_cb", "-Q1") }), "placement of a placement", Some(FUNCTION)),
        ("circle", |p| p.pages[0].symbols[0].function = PLACEMENT, "placement of a placement", Some(0)),
        ("data", |p| p.pages[1].symbols[0].function_text = "Old text".into(), "data of its own", Some(FUNCTION)),
        ("tag", |p| p.pages[1].symbols[0].set_tag("-Q2"), "another device tag", None),
    ];
    let found = |prj: &Project| {
        let an = builtin_analysis(prj);
        verify::verify_with(prj, &an).findings.into_iter().filter(|f| f.message.contains("placement") || f.message.contains("function shown")).collect::<Vec<_>>()
    };
    assert!(found(&project("sl_cb", PageKind::Schematic)).is_empty());
    for (name, change, message, repaired) in cases {
        let mut prj = project("sl_cb", PageKind::Schematic);
        change(&mut prj);
        let findings = found(&prj);
        assert!(!findings.is_empty() && findings.iter().all(|f| f.message.contains(message) && f.repairable == repaired.is_some()), "{name}: {findings:?}");
        let done = verify::repair(&mut prj);
        let Some(function) = repaired else {
            assert_eq!(found(&prj), findings, "{name}: left for the user");
            continue;
        };
        assert!(found(&prj).is_empty(), "{name}");
        assert_eq!(prj.pages[1].symbols.last().unwrap().function, function, "{name}");
        if name == "data" {
            assert!(done.iter().any(|d| d.contains("Old text")), "the dropped text is named: {done:?}");
            assert_eq!(prj.pages[0].symbols[0].function_text, "Feed pump");
        }
    }
}
