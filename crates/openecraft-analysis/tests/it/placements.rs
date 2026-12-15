//! Further placements of a function (roadmap 2.19 PR 2): one function, drawn twice.

use openecraft_analysis::{builtin_analysis, page_svg};
use openecraft_core::geom::p;
use openecraft_core::index::query::IndexDb;
use openecraft_core::index::Index;
use openecraft_core::model::*;
use openecraft_core::netlist::queries::NetQueries;
use openecraft_core::netlist::Netlist;
use openecraft_core::properties::{self, Object, ObjectClass, PropDef};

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
    for page in 0..2 {
        let s = prj.pages[page].symbols[0].clone();
        let a = def.pin_world(0, s.pos, s.rot, s.mirror);
        prj.pages[page].wires.push(Wire { id: 300 + page as u64, a, b: a + p(0.0, -20.0), ..Default::default() });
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
