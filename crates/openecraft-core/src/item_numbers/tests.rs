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
    assert!(shipped("macro").is_empty(), "the macro library is the user's");
    assert_eq!(shipped("panel_macro").len(), panel::macros::BUILTIN.len());
    assert_eq!(shipped("property").len(), properties::builtin().len());
    assert_eq!(shipped("title_block").len(), forms::builtin().len());
    assert_eq!(shipped("page_template").len(), page_templates::builtin().len());
    assert_eq!(shipped("property_scheme").len(), props::builtin_schemes().len());
    assert_eq!(shipped("letter_scheme").len(), letter_codes::BUILTIN.len());
    assert_eq!(shipped("numbering_scheme").len(), item_schemes::builtin().len());
    assert!(shipped("report_scheme").is_empty(), "no report scheme is shipped");
    assert_eq!(number("symbol", "no"), "1.10.20.10.2.0.1.A");
    assert_eq!(number("function_definition", "fn.no"), "1.10.20.10.2.0");
    assert_eq!(number("report_form", "terminal_diagram"), "terminal_diagram.1");
    assert!(shipped("unknown").is_empty());
}

/// The kinds of the built-in schemes, in the order of `list_numbering_schemes`.
fn kinds() -> impl Iterator<Item = &'static str> {
    item_schemes::builtin().iter().map(|s| s.kind)
}

fn number(kind: &str, key: &str) -> String {
    shipped(kind).into_iter().find(|(k, _)| k == key).map(|(_, n)| n.to_string()).unwrap_or_else(|| panic!("{kind} {key}"))
}

#[test]
fn numbers_fit_their_scheme() {
    for kind in kinds() {
        let scheme = item_schemes::scheme(kind).unwrap();
        for (key, number) in shipped(kind) {
            assert!(scheme.fits(&number), "{kind} {key} {number}");
        }
    }
    // Open schemes take any number of segments (`fits`): what their numbers hold instead.
    // These numbers follow from the key alone, so no table pins them.
    assert!(shipped("property").iter().all(|(key, n)| n.to_string() == *key));
    assert!(shipped("panel_macro").iter().all(|(key, n)| n.segments() == [key.as_str()]));
    assert!(shipped("report_form").iter().all(|(key, n)| n.to_string() == format!("{key}.1")));
    assert!(shipped("function_definition").iter().all(|(key, n)| functions::number(key) == Some(n.to_string().as_str())));
}

#[test]
fn numbers_unique_per_kind() {
    // Symbols are unique per symbol set (item_schemes), parts by their part number.
    for kind in kinds().filter(|k| *k != "symbol") {
        let mut seen = BTreeSet::new();
        for (key, number) in shipped(kind) {
            assert!(seen.insert(number.clone()), "{kind} {key}: {number} twice");
        }
    }
}

#[test]
fn plot_frames_by_paper_and_orientation() {
    assert_eq!(number("plot_frame", "A3 landscape"), "A3.landscape.1");
    assert_eq!(number("plot_frame", "A4 portrait"), "A4.portrait.1");
    let order: Vec<String> = shipped("plot_frame").into_iter().map(|(_, n)| n.to_string()).collect();
    assert_eq!(order.first().map(String::as_str), Some("A0.landscape.1"));
}

#[test]
fn macros_by_category_path() {
    assert_eq!(macro_number("Motors / Star-delta", "Fan 1.5 kW").unwrap().segments(), ["Motors", "Star-delta", "Fan 1.5 kW"]);
    assert_eq!(macro_number("", "Motor").unwrap().to_string(), "Motor");
    assert_eq!(macro_number("EPLAN", " ").map(|n| n.to_string()), None);
    // A slash without blanks is part of a flat category, as categories were before.
    assert_eq!(macro_number("I/O modules", "DI 16").unwrap().segments(), ["I/O modules", "DI 16"]);
    assert_eq!(macro_number("AC/DC converters / 24 V", "PSU").unwrap().segments(), ["AC/DC converters", "24 V", "PSU"]);
}

/// A counted item keeps its frozen number; one not in the table takes the next free count of
/// its group, also above the counts of removed items.
#[test]
fn counted_items_keep_their_numbers() {
    assert!(COUNTED.iter().all(|k| item_schemes::scheme(k).is_some()));
    let group = ItemNumber::parse("title_block").unwrap();
    let items = [("New first".to_string(), group.clone()), ("Standard".to_string(), group.clone()), ("New second".to_string(), group)];
    let numbers: Vec<String> = counted("title_block", items).into_iter().map(|(k, n)| format!("{k}={n}")).collect();
    assert_eq!(numbers, ["Standard=title_block.1", "New first=title_block.4", "New second=title_block.5"], "Compact and None keep 2 and 3");
    let a5 = counted("plot_frame", [("A5 portrait".to_string(), ItemNumber::parse("A5.portrait").unwrap()), ("A3 portrait 2".to_string(), ItemNumber::parse("A3.portrait").unwrap())]);
    assert_eq!(a5.iter().map(|(_, n)| n.to_string()).collect::<Vec<_>>(), ["A5.portrait.1", "A3.portrait.2"]);
}

/// Every shipped item of a counted kind has its line in `frozen.tsv`: a new item shows in
/// review, and no line changes. `UPDATE_GOLDEN=1` appends the lines of new items.
#[test]
fn frozen_numbers_cover_shipped_items() {
    let mut lines: Vec<String> = Vec::new();
    for kind in COUNTED {
        for (key, number) in shipped(kind) {
            if !frozen_numbers().contains_key(&(*kind, key.as_str())) {
                lines.push(format!("{kind}\t{key}\t{number}\n"));
            }
        }
    }
    let mut seen = BTreeSet::new();
    for line in FROZEN_TSV.lines() {
        let cells: Vec<&str> = line.split('\t').collect();
        assert!(cells.len() == 3 && COUNTED.contains(&cells[0]) && ItemNumber::parse(cells[2]).is_some(), "{line:?}");
        assert!(seen.insert((cells[0], cells[1])), "{line:?} twice");
    }
    if std::env::var_os("UPDATE_GOLDEN").is_some() && !lines.is_empty() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/item_numbers/frozen.tsv");
        std::fs::write(&path, format!("{FROZEN_TSV}{}", lines.concat())).unwrap();
        return;
    }
    assert!(lines.is_empty(), "items without a frozen number; run with UPDATE_GOLDEN=1: {lines:?}");
}

/// A symbol's copies in the other sets share its number and follow it in the order of the sets.
#[test]
fn symbols_of_one_number_in_set_order() {
    let same: Vec<String> = shipped("symbol").into_iter().filter(|(_, n)| n.to_string() == "1.10.20.10.2.0.1.A").map(|(k, _)| k).collect();
    let sets: Vec<&str> = same.iter().map(|k| item_schemes::symbol_set(symbols::builtin(k).unwrap().category)).collect();
    assert!(same.len() > 1 && same[0] == "no", "{same:?}");
    let order: Vec<usize> = sets.iter().map(|s| item_schemes::SYMBOL_SETS.iter().position(|x| x == s).unwrap()).collect();
    assert!(order.windows(2).all(|w| w[0] < w[1]), "{sets:?}");
}

/// A new item of a counted kind takes the step of the scheme's last segment: the shipped kinds
/// count in ones, a step of 10 goes to the next ten above the frozen counts.
#[test]
fn counted_items_take_the_step_of_their_scheme() {
    assert!(COUNTED.iter().all(|k| step_of(k) == 1), "the shipped kinds count in ones");
    let group = ItemNumber::parse("title_block").unwrap();
    let ten = counted_by("title_block", 10, [("New".to_string(), group.clone()), ("Newer".to_string(), group)]);
    assert_eq!(ten.iter().map(|(_, n)| n.to_string()).collect::<Vec<_>>(), ["title_block.10", "title_block.20"], "1 to 3 are frozen");
}

/// Two macros whose names differ in blanks are two macros with two numbers.
#[test]
fn names_that_differ_in_blanks_have_their_own_numbers() {
    assert_ne!(macro_number("Motors", "Motor"), macro_number("Motors", "Motor "));
    assert_eq!(macro_number("Motors", "Motor ").unwrap().segments(), ["Motors", "Motor "]);
}
