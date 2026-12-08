use super::*;
use std::collections::BTreeSet;

#[test]
fn every_shipped_item_has_a_number() {
    assert_eq!(shipped("symbol").len(), symbols::library().len());
    assert_eq!(shipped("function_definition").len(), functions::builtin().len());
    let parts = openecraft_parts::bundled::default_parts();
    assert!(parts.len() > 1000, "the generic catalog and the bundled ones");
    assert_eq!(shipped("part").len(), parts.len());
    assert_eq!(shipped("plot_frame").len(), frame::builtin().len());
    assert_eq!(shipped("report_form").len(), ReportKind::ALL.len());
    assert_eq!(shipped("macro").len(), panel::macros::BUILTIN.len());
    assert_eq!(shipped("property").len(), properties::builtin().len());
    assert_eq!(shipped("title_block").len(), forms::builtin().len());
    assert_eq!(shipped("page_template").len(), page_templates::builtin().len());
    assert_eq!(shipped("property_scheme").len(), props::builtin_schemes().len());
    assert_eq!(shipped("letter_scheme").len(), letter_codes::BUILTIN.len());
    assert_eq!(shipped("numbering_scheme").len(), item_schemes::builtin().len());
    assert!(shipped("report_scheme").is_empty(), "no report scheme is shipped");
    for kind in KINDS {
        assert!(item_schemes::scheme(kind).is_some(), "{kind} has a scheme");
        if let Some((key, number)) = shipped(kind).first() {
            assert_eq!(item_number(kind, key).as_ref(), Some(number), "{kind} {key}");
        }
    }
    assert_eq!(item_number("symbol", "no").unwrap().to_string(), "1.10.20.10.2.0.1.A");
    assert_eq!(item_number("function_definition", "fn.no").unwrap().to_string(), "1.10.20.10.2.0");
    assert_eq!(item_number("report_form", "terminal_diagram").unwrap().to_string(), "terminal_diagram.1");
    assert_eq!(item_number("symbol", "nothing"), None);
    assert!(shipped("unknown").is_empty());
}

#[test]
fn numbers_fit_their_scheme() {
    for kind in KINDS {
        let scheme = item_schemes::scheme(kind).unwrap();
        for (key, number) in shipped(kind) {
            assert!(scheme.fits(&number), "{kind} {key} {number}");
        }
    }
}

#[test]
fn numbers_unique_per_kind() {
    // Symbols are unique per symbol set (item_schemes), parts by their part number.
    for kind in KINDS.iter().filter(|k| **k != "symbol") {
        let mut seen = BTreeSet::new();
        for (key, number) in shipped(kind) {
            assert!(seen.insert(number.clone()), "{kind} {key}: {number} twice");
        }
    }
}

#[test]
fn plot_frames_by_paper_and_orientation() {
    assert_eq!(item_number("plot_frame", "A3 landscape").unwrap().to_string(), "A3.landscape.1");
    assert_eq!(item_number("plot_frame", "A4 portrait").unwrap().to_string(), "A4.portrait.1");
    let order: Vec<String> = shipped("plot_frame").into_iter().map(|(_, n)| n.to_string()).collect();
    assert_eq!(order.first().map(String::as_str), Some("A0.landscape.1"));
}

#[test]
fn macros_by_category_path() {
    assert_eq!(macro_number("Motors / Star-delta", "Fan 1.5 kW").unwrap().segments(), ["Motors", "Star-delta", "Fan 1.5 kW"]);
    assert_eq!(macro_number("", "Motor").unwrap().to_string(), "Motor");
    assert_eq!(macro_number("EPLAN", " ").map(|n| n.to_string()), None);
    assert!(shipped("macro").iter().all(|(_, n)| n.segments()[0] == "panel"));
}

/// The numbers of every shipped kind but symbols (frozen in their own table) and parts (data
/// of the catalogs): a change shows in review. `UPDATE_GOLDEN=1` rewrites the file.
#[test]
fn golden_item_numbers() {
    let mut text = String::new();
    for kind in KINDS.iter().filter(|k| !matches!(**k, "symbol" | "part")) {
        for (key, number) in shipped(kind) {
            text.push_str(&format!("{kind}\t{key}\t{number}\n"));
        }
    }
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/item_numbers/golden.tsv");
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::write(&path, &text).unwrap();
    }
    let golden = std::fs::read_to_string(&path).unwrap_or_default().replace("\r\n", "\n");
    assert!(golden == text, "item numbers changed; run with UPDATE_GOLDEN=1 and review the diff of {}", path.display());
}
