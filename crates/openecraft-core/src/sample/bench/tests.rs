use super::*;
use crate::analysis::Analysis;
use crate::issue::Severity;

#[test]
fn same_seed_same_project() {
    assert_eq!(bench_project(120, 7).to_json(), bench_project(120, 7).to_json());
    assert_ne!(bench_project(120, 7).to_json(), bench_project(120, 8).to_json());
    assert_eq!(bench_project(120, 7).pages.iter().map(|p| p.symbols.len()).sum::<usize>(), 2041);
}

#[test]
fn has_the_pages_and_a_mix_of_objects() {
    let prj = bench_project(120, 1);
    assert_eq!(prj.pages.len(), 120);
    assert_eq!(prj.pages.iter().filter(|p| matches!(p.kind, PageKind::Report(_))).count(), 2);
    assert!(!prj.cables.is_empty());
    let all: Vec<&SymbolInst> = prj.pages.iter().flat_map(|p| &p.symbols).collect();
    assert!(all.iter().any(|s| s.sym == "term") && all.iter().any(|s| s.sym == "plc_in") && all.iter().any(|s| s.sym == "coil"));
}

#[test]
fn checks_find_no_errors_or_warnings() {
    let prj = bench_project(120, 1);
    let problems: Vec<String> = Analysis::build(&prj).issues.iter().filter(|i| i.severity <= Severity::Warning).map(|i| i.message()).collect();
    assert!(problems.is_empty(), "{problems:#?}");
}

#[test]
fn big_page_has_its_entities() {
    let prj = big_page_project(3);
    assert_eq!(prj.pages.len(), 1);
    let pg = &prj.pages[0];
    let drawn = crate::ref_drawing::geometry(&pg.ref_drawings[0]).as_ref().as_ref().expect("drawing").items.len();
    assert_eq!((pg.symbols.len(), pg.wires.len(), pg.texts.len(), drawn), (10_000, 50_000, 20_000, 20_000));
    assert_eq!(pg.symbols.len() + pg.wires.len() + pg.texts.len() + drawn, BIG_PAGE_ENTITIES);
    assert!(crate::frame::of_page(&prj, 0).size().0 > 1000.0, "an A0 page");
    assert_eq!(big_page_project(3).pages[0].symbols, pg.symbols, "the same seed gives the same page");
}
