use openecraft_core::text::*;

use openecraft_core::geom::p;
use openecraft_core::model::{Project, SymbolInst, TextItem};

#[test]
fn path_function_text_applies_to_the_functions_of_its_column() {
    let mut prj = Project::default();
    let frame = openecraft_core::frame::of_page(&prj, 0);
    let (c0, c1) = (frame.area().min.x + 2.0, frame.area().min.x + frame.column_width() + 2.0);
    let page = &mut prj.pages[0];
    page.texts.push(TextItem { id: 10, pos: p(c0, 40.0), text: "Pump 1".into(), path_function: true, ..Default::default() });
    page.texts.push(TextItem { id: 11, pos: p(c1, 40.0), text: "ignored".into(), ..Default::default() });
    page.symbols.push(SymbolInst { id: 1, sym: "coil".into(), pos: p(c0, 100.0), tag: "-K1".into(), ..Default::default() });
    page.symbols.push(SymbolInst { id: 2, sym: "coil".into(), pos: p(c0, 160.0), tag: "-K2".into(), function_text: "own".into(), ..Default::default() });
    page.symbols.push(SymbolInst { id: 3, sym: "coil".into(), pos: p(c1, 100.0), tag: "-K3".into(), ..Default::default() });
    let s = |id: u64| prj.pages[0].symbols.iter().find(|s| s.id == id).unwrap();
    assert_eq!(function_text(&prj, 0, s(1)), "Pump 1");
    assert_eq!(function_text(&prj, 0, s(2)), "own", "an own function text wins");
    assert_eq!(function_text(&prj, 0, s(3)), "", "a plain text in the next column is no path function text");
    assert_eq!(path_text(&prj, 0, p(c0, 200.0)).map(|t| t.id), Some(10));
    assert!(path_text(&prj, 1, p(c0, 200.0)).is_none(), "no such page");

    // The reports take it over.
    let an = openecraft_analysis::builtin_analysis(&prj);
    let table = an.report(&prj, openecraft_core::model::ReportKind::DeviceList).unwrap();
    let col = table.header_texts().iter().position(|h| *h == "Function text").unwrap();
    let row = |tag: &str| table.rows.iter().find(|r| r[0] == tag).map(|r| r[col].clone()).unwrap();
    assert_eq!(row("-K1"), "Pump 1");
    assert_eq!(row("-K2"), "own");
}
