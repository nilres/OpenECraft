use super::*;
use crate::model::{Page, PageKind};
use crate::symbols;

/// A project with the function -Q1 (id 100, "Pump") on page 0 and its placement (id 200) on page 1.
fn project() -> Project {
    let mut prj = Project { pages: vec![Page::new(1, "1", "Schematic", PageKind::Schematic), Page::new(2, "2", "Single line", PageKind::Schematic)], ..Project::default() };
    prj.pages[0].symbols.push(symbol(100, "-Q1", 0, "Pump"));
    prj.pages[1].symbols.push(symbol(200, "-Q1", 100, ""));
    prj
}

fn symbol(id: u64, tag: &str, function: u64, text: &str) -> SymbolInst {
    let mut s = SymbolInst { id, sym: "coil".into(), function, function_text: text.into(), ..SymbolInst::default() };
    s.set_tag(tag);
    s
}

#[test]
fn a_placement_reads_its_function_and_a_function_itself() {
    let prj = project();
    let (f, s) = (&prj.pages[0].symbols[0], &prj.pages[1].symbols[0]);
    assert_eq!(prj.function_of(s).function_text, "Pump");
    assert_eq!(prj.function_place(s).map(|(page, f)| (page, f.id)), Some((0, 100)));
    assert_eq!((prj.function_of(f).id, prj.function_place(f)), (100, None));
    assert_eq!((prj.function_id(200), prj.function_id(100)), (Ok(100), Ok(100)));
}

#[test]
fn a_dangling_chained_or_retagged_link_resolves_to_the_symbol_itself() {
    for (name, function, tag) in [("missing", 999, "-Q1"), ("itself", 200, "-Q1"), ("a chain", 300, "-Q1"), ("another device", 100, "-Q2")] {
        let mut prj = project();
        prj.pages[0].symbols.push(symbol(300, "-Q1", 100, ""));
        prj.pages[1].symbols[0] = symbol(200, tag, function, "");
        let s = &prj.pages[1].symbols[0];
        assert_eq!(prj.function_of(s).id, 200, "{name}");
        assert!(prj.function_id(200).is_err(), "{name}: an edit has nowhere to go");
    }
}

#[test]
fn a_link_that_does_not_hold_says_why() {
    let fault = |prj: &Project| link_fault(prj, &prj.pages[1].symbols[0]);
    assert_eq!(fault(&project()), None);
    assert_eq!(link_fault(&project(), &project().pages[0].symbols[0]), None, "a function has no link");
    for (function, tag, expected) in [(999, "-Q1", Fault::Missing), (300, "-Q1", Fault::Chain), (100, "-Q2", Fault::Tag)] {
        let mut prj = project();
        prj.pages[0].symbols.push(symbol(300, "-Q1", 100, ""));
        prj.pages[1].symbols[0] = symbol(200, tag, function, "");
        assert_eq!(fault(&prj), Some(expected));
        assert_eq!(faults(&prj).into_iter().find(|f| f.1 == 200), Some((1, 200, expected)), "as the verification has it");
    }
}

#[test]
fn lookups_stay_right_after_symbols_and_pages_move() {
    let mut prj = project();
    let text = |prj: &Project| {
        let s = prj.pages.iter().flat_map(|p| &p.symbols).find(|s| s.id == 200).unwrap();
        prj.function_of(s).function_text.clone()
    };
    assert_eq!(text(&prj), "Pump");
    let before = prj.clone();
    prj.pages[0].symbols.insert(0, symbol(400, "-Q1", 0, "Other"));
    assert_eq!(text(&prj), "Pump", "another symbol took its place in the list");
    prj.pages.swap(0, 1);
    assert_eq!(text(&prj), "Pump", "its page moved");
    assert_eq!(text(&before), "Pump", "a clone with the old order shares the lookups");
    prj.pages[1].symbols.retain(|s| s.id != 100);
    assert_eq!(text(&prj), "", "the function is gone");
}

#[test]
fn a_placement_counts_as_an_overview() {
    let def = symbols::builtin("coil").unwrap();
    assert_eq!(symbol(1, "-Q1", 0, "").func(def), def.func);
    assert_ne!(def.func, Func::Overview);
    assert_eq!(symbol(1, "-Q1", 100, "").func(def), Func::Overview);
}

#[test]
fn a_project_without_placements_writes_no_function_key() {
    let json = |s: &SymbolInst| serde_json::to_value(s).unwrap();
    let prj = project();
    assert_eq!(json(&prj.pages[0].symbols[0]).get("function"), None);
    assert_eq!(json(&prj.pages[1].symbols[0])["function"], 100);
}

#[test]
fn the_link_survives_save_and_open_and_its_number_is_not_given_again() {
    let mut prj = project();
    prj.pages[1].symbols[0].function = 5_000;
    prj.next_id = 1;
    let mut back = Project::from_json(&prj.to_json()).unwrap();
    assert_eq!(back.pages[1].symbols[0].function, 5_000);
    assert!(back.new_id() > 5_000, "a new symbol must not become the function of a dangling link");
}

#[test]
fn a_property_of_a_function_is_read_without_a_search_for_its_placements() {
    use crate::properties::{get, keep_device_symbols, Object};
    let mut prj = Project { pages: vec![Page::new(1, "1", "", crate::model::PageKind::Schematic)], ..Default::default() };
    for id in 10..13 {
        prj.pages[0].symbols.push(SymbolInst { id, tag: "-K1".into(), function_text: format!("Text {id}"), ..Default::default() });
    }
    let _kept = keep_device_symbols(&prj);
    for id in 10..13 {
        assert_eq!(get(&prj, &Object::Function(id), "function.function_text"), format!("Text {id}"));
    }
    assert!(prj.places().is_empty(), "every entry is a search through the pages");
}
