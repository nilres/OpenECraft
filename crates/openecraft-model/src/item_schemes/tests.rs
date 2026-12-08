use super::*;
use crate::functions;
use crate::symbols;
use std::collections::BTreeSet;

fn n(text: &str) -> ItemNumber {
    ItemNumber::parse(text).unwrap()
}

const LABELS: &[(&str, Label)] = &[("1", open("One")), ("1.10", closed("Ten")), ("1.10.20", open("Twenty")), ("1.30.10", open("Thirty-ten")), ("2", open("Two"))];

fn scheme(depth: usize, labels: &'static [(&'static str, Label)]) -> NumberingScheme {
    NumberingScheme { kind: "test", segments: SYMBOL_SEGMENTS, rest: false, open: false, tree_depth: depth, labels }
}

fn numbered(list: &[&str]) -> Vec<(ItemNumber, String)> {
    list.iter().map(|t| (n(t), t.to_string())).collect()
}

fn titles<T>(nodes: &[Node<T>]) -> Vec<&str> {
    nodes.iter().map(|n| n.title.as_str()).collect()
}

#[test]
fn builtin_schemes_are_valid() {
    let kinds: BTreeSet<&str> = builtin().iter().map(|s| s.kind).collect();
    assert_eq!(kinds.len(), builtin().len(), "one scheme per kind");
    for kind in ["symbol", "function_definition", "part", "plot_frame", "report_form", "macro", "property", "title_block", "page_template", "report_scheme", "property_scheme", "letter_scheme", "numbering_scheme"] {
        assert!(super::scheme(kind).is_some(), "{kind}");
    }
    for s in builtin() {
        assert!(!s.segments.is_empty() && (s.open || s.tree_depth <= s.segments.len()), "{}", s.kind);
        assert!(s.segments.iter().all(|g| g.step > 0 && !g.key.is_empty() && !g.name.is_empty()), "{}", s.kind);
        for (prefix, label) in s.labels {
            let p = ItemNumber::parse(prefix).unwrap_or_else(|| panic!("{prefix}"));
            assert!(p.len() <= s.tree_depth && !label.name.is_empty(), "{} {prefix}", s.kind);
        }
    }
    assert_eq!(super::scheme("symbol").unwrap().segments.len(), 8);
    assert_eq!(super::scheme("function_definition").unwrap().segments.len(), 6);
    for c in FnCategory::ALL {
        assert!(super::scheme("symbol").unwrap().label(&n(category_prefix(c))).is_some(), "{c:?}");
    }
}

#[test]
fn tree_follows_segments() {
    let root = tree(&scheme(3, LABELS), numbered(&["1.10.20.10.2.0.1.A", "1.10.20.10.2.0.2.A", "1.10.30.10.2.0.1.A", "2.10.10.10.2.0.1.A"]));
    assert_eq!(titles(&root.children), ["One", "Two"]);
    let one = &root.children[0];
    assert_eq!(one.prefix, "1", "1 holds only 1.10 and takes its content");
    assert_eq!(titles(&one.children), ["Twenty"]);
    assert_eq!(one.children[0].items.len(), 2);
    assert_eq!(root.count(), 4);
}

#[test]
fn unlabelled_levels_fold() {
    // 1.30 has no title on a level that has titles, so 1.30.10 hangs below 1; 1.10.30 has
    // none either, so its item moves up to 1.10.
    let root = tree(&scheme(3, LABELS), numbered(&["1.10.20.10.2.0.1.A", "1.10.30.10.2.0.1.A", "1.30.10.10.2.0.1.A"]));
    let one = &root.children[0];
    assert_eq!(titles(&one.children), ["Ten", "Thirty-ten"]);
    let ten = &one.children[0];
    assert_eq!(titles(&ten.children), ["Twenty"]);
    assert_eq!(ten.items.iter().map(|i| i.1.as_str()).collect::<Vec<_>>(), ["1.10.30.10.2.0.1.A"]);
}

#[test]
fn single_child_merges() {
    let root = tree(&scheme(3, &[]), numbered(&["1.10.20.10.2.0.1.A", "1.10.20.10.2.0.2.A"]));
    assert_eq!(root.children.len(), 1);
    let node = &root.children[0];
    assert!(node.title.ends_with(" 1"), "{}", node.title);
    assert!(node.children.is_empty());
    assert_eq!(node.items.len(), 2);
}

#[test]
fn items_sorted_by_number() {
    let root = tree(&scheme(1, &[]), numbered(&["1.10", "1.9", "1.n", "1.2.5", "3", "2.1"]));
    assert_eq!(root.items.iter().map(|i| i.1.as_str()).collect::<Vec<_>>(), ["3"], "a number as short as the level stays above it");
    assert_eq!(root.children.iter().map(|c| c.prefix.as_str()).collect::<Vec<_>>(), ["1", "2"]);
    assert_eq!(root.children[0].items.iter().map(|i| i.1.as_str()).collect::<Vec<_>>(), ["1.2.5", "1.9", "1.10", "1.n"]);
}

#[test]
fn closed_labels_and_large_nodes_start_closed() {
    let mut list = numbered(&["1.10.20.10.2.0.1.A", "1.30.10.10.2.0.1.A", "2.20.10.10.2.0.1.A", "2.20.10.10.2.0.2.A"]);
    list.extend((1..=LARGE_NODE + 1).map(|i| (n(&format!("1.10.30.10.2.0.{i}.A")), String::new())));
    let root = tree(&scheme(3, LABELS), list);
    let ten = &root.children[0].children[0];
    assert_eq!(ten.title, "Ten");
    assert!(!ten.initially_open, "closed by its label and by its size");
    assert!(ten.children[0].initially_open);
    let two = &root.children[1];
    assert!(two.initially_open);
    let root = tree(&scheme(1, &[]), (0..=LARGE_NODE).map(|i| (n(&format!("1.{i}")), ())).collect());
    assert!(!root.children[0].initially_open);
}

#[test]
fn title_falls_back_to_segment() {
    let frames = super::scheme("plot_frame").unwrap();
    let root = tree(frames, numbered(&["A3.landscape.1", "A3.portrait.1", "A4.portrait.1"]));
    let paper = openecraft_i18n::tr("Paper size");
    assert_eq!(titles(&root.children), [format!("{paper} A3"), format!("{paper} A4")]);
    let orientation = openecraft_i18n::tr("Orientation");
    assert_eq!(titles(&root.children[0].children), [format!("{orientation} landscape"), format!("{orientation} portrait")]);
}

#[test]
fn open_schemes_name_levels_by_value() {
    let macros = super::scheme("macro").unwrap();
    let root = tree(macros, numbered(&["Motors.Star-delta.Fan", "Motors.Star-delta.Pump", "Motors.Direct", "Lighting.Lamp", "Single"]));
    assert_eq!(titles(&root.children), ["Lighting", "Motors"]);
    assert_eq!(titles(&root.children[1].children), ["Star-delta"]);
    assert_eq!(root.items.len(), 1);
    let root = tree(macros, numbered(&["Motors.Star-delta.Fan"]));
    assert_eq!(titles(&root.children), ["Motors / Star-delta"]);
}

#[test]
fn every_function_definition_numbered_uniquely() {
    let fd = super::scheme("function_definition").unwrap();
    let mut seen = BTreeSet::new();
    for d in functions::builtin() {
        let number = n(functions::number(&d.key).unwrap());
        assert!(fd.fits(&number), "{} {number}", d.key);
        assert!(number.starts_with(&n(category_prefix(d.category))), "{} {number} lies in its category", d.key);
        assert!(seen.insert(number.clone()), "{} {number} twice", d.key);
    }
}

#[test]
fn every_symbol_numbered() {
    let sym = super::scheme("symbol").unwrap();
    for d in symbols::library() {
        let number = symbol_number(d.key).unwrap_or_else(|| panic!("{} has no number: run `cargo run -p openecraft-model --example number_items`", d.key));
        assert!(sym.fits(number), "{} {number}", d.key);
    }
}

#[test]
fn symbols_tsv_has_no_stale_keys() {
    let mut keys = BTreeSet::new();
    for line in SYMBOLS_TSV.lines() {
        let (key, number) = line.split_once('\t').unwrap_or_else(|| panic!("{line:?}"));
        assert!(ItemNumber::parse(number).is_some(), "{line:?}");
        assert!(symbols::builtin(key).is_some(), "{key} is no built-in symbol");
        assert!(keys.insert(key), "{key} twice");
    }
}

#[test]
fn symbol_number_extends_its_definition() {
    let prj = crate::model::Project::default();
    for d in symbols::library() {
        let key = symbols::iec_equivalent(d.key).unwrap_or(d.key);
        let def = functions::default_for_symbol(&prj, key);
        let number = symbol_number(d.key).unwrap();
        assert_eq!(number.prefix(6).to_string(), functions::number(&def.key).unwrap(), "{} under {}", d.key, def.key);
    }
}

#[test]
fn points_segment_matches_pin_count() {
    for d in symbols::library() {
        let points = &symbol_number(d.key).unwrap().segments()[4];
        if points != "n" {
            assert_eq!(points.parse::<usize>().ok(), Some(d.pins.len()), "{} {points}", d.key);
        }
    }
}

#[test]
fn national_symbols_share_iec_number() {
    let mut first = BTreeSet::new();
    for d in symbols::library() {
        let Some(iec) = symbols::iec_equivalent(d.key) else { continue };
        let (own, theirs) = (symbol_number(d.key).unwrap(), symbol_number(iec).unwrap());
        // The first copy of an IEC symbol in a set has its number; a second one (GB's
        // KM and KA coils) a further one of the same definition.
        if first.insert((symbol_set(d.category), iec)) {
            assert_eq!(own, theirs, "{} like {iec}", d.key);
        } else {
            assert_eq!(own.prefix(6), theirs.prefix(6), "{} like {iec}", d.key);
        }
    }
    assert_eq!(symbol_number("nfpa_no"), symbol_number("no"));
}

#[test]
fn numbers_unique_per_set() {
    let mut seen = BTreeSet::new();
    for d in symbols::library() {
        assert!(seen.insert((symbol_set(d.category), symbol_number(d.key).unwrap())), "{} shares {} in its set", d.key, symbol_number(d.key).unwrap());
    }
}
