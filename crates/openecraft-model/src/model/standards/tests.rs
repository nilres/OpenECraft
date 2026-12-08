use super::*;
use serde_json::{json, Value};

/// The key of the test item of `kind`.
fn key_of(kind: &str) -> &'static str {
    match kind {
        "report_form" => "parts_list",
        "plot_style_table" | "dictionary" => ONE,
        _ => "user:k",
    }
}

/// A library with one item of every kind, `text` telling them apart where an item has a text.
fn library(text: &str) -> Library {
    let named = |field: &str| json!([{ field: "user:k" }]);
    let value = json!({
        "part": [{ "number": "user:k", "description": text }],
        "symbol": [{ "key": "user:k", "name": text }],
        "title_block": named("name"),
        "plot_frame": named("name"),
        "macro": [{ "name": "user:k", "description": text }],
        "report_scheme": [{ "name": "user:k", "kind": "parts_list" }],
        "property_scheme": named("name"),
        "function_definition": named("key"),
        "property": named("key"),
        "table": named("name"),
        "page_template": named("name"),
        "layer": named("name"),
        "report_form": { "parts_list": {} },
        "rule_set": named("name"),
        "plot_style_table": { "color_dependent": true, "styles": [] },
        "dictionary": { "Motor": { "de": text } },
    });
    serde_json::from_value(value).unwrap()
}

/// A project whose General has the items of `lib`.
fn with_general(lib: Library) -> Project {
    let mut prj = Project { parts: lib.part, symbols: lib.symbol, page_templates: lib.page_template, layers: lib.layer, plot_table: lib.plot_style_table, ..Default::default() };
    prj.forms.title_blocks = lib.title_block;
    prj.forms.frames = lib.plot_frame;
    prj.layout.macros = lib.macros;
    prj.forms.schemes = lib.report_scheme;
    prj.property_db.schemes = lib.property_scheme;
    prj.property_db.functions = lib.function_definition;
    prj.property_db.properties = lib.property;
    prj.property_db.replacements = lib.table;
    prj.forms.reports = lib.report_form;
    prj.electrical.rule_sets = lib.rule_set;
    prj.languages.dictionary = lib.dictionary;
    prj
}

/// Every typed lookup gives the item of `standard`.
fn typed_lookups_from(prj: &Project, standard: &str) {
    let s = prj.shelf(standard).unwrap();
    let id = ReportId::new("parts_list");
    assert!(std::ptr::eq(prj.library_part("user:k").unwrap(), &s.part[0]));
    assert!(std::ptr::eq(prj.library_title_block("user:k").unwrap(), &s.title_block[0]));
    assert!(std::ptr::eq(prj.library_plot_frame("user:k").unwrap(), &s.plot_frame[0]));
    assert!(std::ptr::eq(prj.library_macro("user:k").unwrap(), &s.macros[0]));
    assert!(std::ptr::eq(prj.library_report_scheme(id, "user:k").unwrap(), &s.report_scheme[0]));
    assert!(std::ptr::eq(prj.library_property_scheme("user:k").unwrap(), &s.property_scheme[0]));
    assert!(std::ptr::eq(prj.library_function("user:k").unwrap(), &s.function_definition[0]));
    assert!(std::ptr::eq(prj.library_property("user:k").unwrap(), &s.property[0]));
    assert!(std::ptr::eq(prj.library_table("user:k").unwrap(), &s.table[0]));
    assert!(std::ptr::eq(prj.library_page_template("user:k").unwrap(), &s.page_template[0]));
    assert!(std::ptr::eq(prj.library_layer("user:k").unwrap(), &s.layer[0]));
    assert!(std::ptr::eq(prj.library_report_form(id).unwrap(), &s.report_form[&id]));
    assert!(std::ptr::eq(prj.library_rule_set("user:k").unwrap(), &s.rule_set[0]));
    assert!(std::ptr::eq(prj.library_plot_table().unwrap(), s.plot_style_table.unwrap()));
    assert!(std::ptr::eq(prj.library_dictionary(), s.dictionary));
}

#[test]
fn lookups_follow_the_list_for_every_kind() {
    let mut prj = with_general(library("general"));
    prj.standards.libraries.insert("iec".into(), library("iec"));
    // IEC holds the items but is not in the list: General answers.
    for kind in KINDS {
        assert_eq!(prj.resolve(kind, key_of(kind)).unwrap().standard, GENERAL, "{kind}");
    }
    typed_lookups_from(&prj, GENERAL);

    prj.standards.order = vec!["iec".into()];
    for kind in KINDS {
        assert_eq!(prj.resolve(kind, key_of(kind)), Some(Resolved { standard: "iec", pinned: false }), "{kind}");
    }
    typed_lookups_from(&prj, "iec");
    assert_eq!(prj.symbol("user:k").unwrap().name, "iec");
    assert_eq!(prj.resolved_languages().translate("Motor", "de"), "iec");

    // A key only General has still resolves; one no standard has does not.
    prj.parts.push(serde_json::from_value(json!({ "number": "only-general" })).unwrap());
    assert_eq!(prj.resolve("part", "only-general").unwrap().standard, GENERAL);
    assert!(prj.resolve("part", "nowhere").is_none());
    assert!(prj.library_part("nowhere").is_none());

    // A kind with a list of its own: the frames come from General, the rest from IEC.
    prj.standards.kinds.insert("plot_frame".into(), vec![]);
    assert_eq!(prj.resolve("plot_frame", "user:k").unwrap().standard, GENERAL);
    assert_eq!(prj.resolve("symbol", "user:k").unwrap().standard, "iec");
}

#[test]
fn the_first_standard_of_the_list_that_has_the_key_wins() {
    let mut prj = with_general(library("general"));
    prj.standards.libraries.insert("nfpa".into(), library("nfpa"));
    prj.standards.libraries.insert("acme".into(), Library { symbol: library("acme").symbol, ..Default::default() });
    prj.standards.order = vec!["acme".into(), "nfpa".into()];
    assert_eq!(prj.resolve("symbol", "user:k").unwrap().standard, "acme");
    assert_eq!(prj.resolve("plot_frame", "user:k").unwrap().standard, "nfpa");
    assert_eq!(prj.symbol("user:k").unwrap().name, "acme");
    // The list of a kind: each key once, as it resolves.
    let parts = prj.resolved_items("part", |s| s.part, |p| &p.number);
    assert_eq!(parts.len(), 1);
    assert_eq!(parts[0].description, "nfpa");
    // Switching standards is editing the list: the symbols resolve again at once.
    prj.standards.order = vec!["nfpa".into(), "acme".into()];
    assert_eq!(prj.symbol("user:k").unwrap().name, "nfpa");
    prj.standards.order.clear();
    assert_eq!(prj.symbol("user:k").unwrap().name, "general");
}

#[test]
fn a_pinned_item_stays_when_a_standard_in_front_gains_its_key() {
    let mut prj = with_general(library("general"));
    prj.standards.libraries.insert("nfpa".into(), library("nfpa"));
    prj.standards.order = vec!["acme".into(), "nfpa".into()];
    prj.standards.pins.entry("symbol".into()).or_default().insert("user:k".into(), "nfpa".into());
    prj.standards.pins.entry("macro".into()).or_default().insert("user:k".into(), GENERAL.into());
    assert_eq!(prj.resolve("symbol", "user:k"), Some(Resolved { standard: "nfpa", pinned: true }));
    // ACME, in front of NFPA, gains the same symbol and macro: the pinned ones stay.
    prj.standards.libraries.insert("acme".into(), library("acme"));
    assert_eq!(prj.resolve("symbol", "user:k"), Some(Resolved { standard: "nfpa", pinned: true }));
    assert_eq!(prj.symbol("user:k").unwrap().name, "nfpa");
    assert_eq!(prj.library_macro("user:k").unwrap().description, "general");
    assert_eq!(prj.resolved_items("macro", |s| s.macros, |m| &m.name)[0].description, "general");
    // What is not pinned follows the list.
    assert_eq!(prj.library_part("user:k").unwrap().description, "acme");
    // A pin to a standard that lost the item falls back to the list.
    prj.standards.libraries.get_mut("nfpa").unwrap().symbol = Default::default();
    assert_eq!(prj.resolve("symbol", "user:k"), Some(Resolved { standard: "acme", pinned: false }));
    assert_eq!(prj.symbol("user:k").unwrap().name, "acme");
}

#[test]
fn items_of_standards_further_down_are_listed() {
    let mut prj = with_general(library("general"));
    assert!(prj.lower_standard_items().is_empty());
    let frames = |names: &[&str]| -> Library { serde_json::from_value(json!({ "plot_frame": names.iter().map(|n| json!({ "name": n })).collect::<Vec<Value>>() })).unwrap() };
    prj.standards.libraries.insert("nfpa".into(), frames(&["A3"]));
    prj.standards.libraries.insert("iec".into(), frames(&["A3", "A4"]));
    prj.standards.order = vec!["nfpa".into(), "iec".into()];
    // NFPA is the first with plot frames: the A4 of IEC is listed, those of General and NFPA not.
    let lower = prj.lower_standard_items();
    assert_eq!(lower, vec![Lower { kind: "plot_frame", key: "A4".into(), standard: "iec", first: "nfpa" }]);
    // Pinned on purpose: not listed.
    prj.standards.pins.entry("plot_frame".into()).or_default().insert("A4".into(), "iec".into());
    assert!(prj.lower_standard_items().is_empty());
    // A list without IEC: nothing comes from further down.
    prj.standards.pins.clear();
    prj.standards.order = vec!["nfpa".into()];
    assert!(prj.lower_standard_items().is_empty());
}

#[test]
fn a_project_without_standards_loads_and_resolves_as_before() {
    let mut prj = with_general(library("general"));
    let json = serde_json::to_value(&prj).unwrap();
    assert!(json.get("standards").is_none(), "General alone writes nothing");
    let back: Project = serde_json::from_value(json).unwrap();
    assert!(back.standards.is_default());
    assert_eq!(back.standards.list("symbol"), [GENERAL]);
    typed_lookups_from(&back, GENERAL);
    assert!(back.symbol_lists().is_none());
    // A list naming standards that hold nothing changes no lookup.
    prj.standards.order = vec!["iec".into()];
    typed_lookups_from(&prj, GENERAL);
    // With standards, they round-trip.
    prj.standards.libraries.insert("iec".into(), library("iec"));
    prj.standards.pins.entry("part".into()).or_default().insert("user:k".into(), GENERAL.into());
    let back: Project = serde_json::from_value(serde_json::to_value(&prj).unwrap()).unwrap();
    assert_eq!(back.standards, prj.standards);
}

#[test]
fn names_of_standards_are_folder_names() {
    assert_eq!(Standards::name(" NFPA ").as_deref(), Some("nfpa"));
    assert_eq!(Standards::name("acme-2").as_deref(), Some("acme-2"));
    for bad in ["", " ", "a/b", "..", "a b"] {
        assert!(Standards::name(bad).is_none(), "{bad}");
    }
    let s = Standards { order: vec!["acme".into(), GENERAL.into(), "acme".into(), "iec".into()], ..Default::default() };
    assert_eq!(s.list("symbol"), ["acme", "iec", GENERAL]);
}
