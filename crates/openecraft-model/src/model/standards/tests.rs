use super::*;
use crate::model::{FORMAT, STANDARDS_FORMAT};
use serde_json::{json, Value};

/// The key of the test item of `kind`.
fn key_of(kind: &str) -> &'static str {
    if kind == "plot_style_table" { ONE } else { "user:k" }
}

/// A library with one item of every kind a standard holds, `text` telling them apart.
fn library(text: &str) -> Library {
    let value = json!({
        "plot_frame": [{ "name": "user:k", "title_block": text }],
        "macro": [{ "name": "user:k", "description": text }],
        "page_template": [{ "name": "user:k", "description": text }],
        "plot_style_table": { "color_dependent": true, "styles": [] },
    });
    serde_json::from_value(value).unwrap()
}

/// A project whose General has the items of `lib`.
fn with_general(lib: Library) -> Project {
    let mut prj = Project { page_templates: lib.page_template, plot_table: lib.plot_style_table, ..Default::default() };
    prj.forms.frames = lib.plot_frame;
    prj.layout.macros = lib.macros;
    prj
}

/// Every lookup gives the item of `standard`.
fn lookups_from(prj: &Project, standard: &str) {
    let s = prj.shelf(standard).unwrap();
    assert!(std::ptr::eq(prj.library_plot_frame("user:k").unwrap(), &s.plot_frame[0]));
    assert!(std::ptr::eq(prj.library_plot_table().unwrap(), s.plot_style_table.unwrap()));
    assert!(std::ptr::eq(prj.resolved_items("macro", |s| s.macros, |m| &m.name)[0], &s.macros[0]));
    assert!(std::ptr::eq(prj.resolved_items("page_template", |s| s.page_template, |t| &t.name)[0], &s.page_template[0]));
}

#[test]
fn lookups_follow_the_list_for_every_kind() {
    let mut prj = with_general(library("general"));
    prj.standards.libraries.insert("iec".into(), library("iec"));
    // IEC holds the items but is not in the list: General answers.
    for kind in HELD {
        assert_eq!(prj.resolve(kind, key_of(kind)).unwrap().standard, GENERAL, "{kind}");
    }
    lookups_from(&prj, GENERAL);

    prj.standards.order = vec!["iec".into()];
    for kind in HELD {
        assert_eq!(prj.resolve(kind, key_of(kind)), Some(Resolved { standard: "iec", pinned: false }), "{kind}");
        assert_eq!(prj.shadowed(kind, key_of(kind)), Some("iec"));
        assert!(prj.refuse_shadowed(kind, key_of(kind)).unwrap_err().contains("iec"));
    }
    lookups_from(&prj, "iec");
    assert_eq!(prj.resolved_items("plot_frame", |s| s.plot_frame, |f| &f.name).len(), 1);

    // A key only General has still resolves, and can be edited; one no standard has does not resolve.
    prj.forms.frames.push(serde_json::from_value(json!({ "name": "only-general" })).unwrap());
    assert_eq!(prj.resolve("plot_frame", "only-general").unwrap().standard, GENERAL);
    assert!(prj.refuse_shadowed("plot_frame", "only-general").is_ok());
    assert!(prj.resolve("plot_frame", "nowhere").is_none());
    assert!(prj.library_plot_frame("nowhere").is_none());

    // A kind with a list of its own: the frames come from General, the rest from IEC.
    prj.standards.kinds.insert("plot_frame".into(), vec![]);
    assert_eq!(prj.resolve("plot_frame", "user:k").unwrap().standard, GENERAL);
    assert_eq!(prj.resolve("macro", "user:k").unwrap().standard, "iec");
}

#[test]
fn kinds_a_standard_cannot_hold_are_kept_unused_and_written_back() {
    // A library of a newer version naming parts or symbols: this version uses none of them,
    // nor finds a key of those kinds in a standard, but writes them back as they were.
    let value = json!({ "part": [{ "number": "K1" }], "symbol": [{ "key": "user:k" }], "plot_frame": [{ "name": "F" }] });
    let lib: Library = serde_json::from_value(value.clone()).unwrap();
    assert_eq!(lib.plot_frame.len(), 1);
    assert!(!Library { plot_frame: Vec::new(), ..lib.clone() }.is_empty(), "a library holding only unknown kinds is not dropped");
    let back = serde_json::to_value(&lib).unwrap();
    assert_eq!((&back["part"], &back["symbol"]), (&value["part"], &value["symbol"]));
    let mut prj = Project::default();
    prj.standards.libraries.insert("iec".into(), lib);
    prj.standards.order = vec!["iec".into()];
    for kind in KINDS.iter().filter(|k| !HELD.contains(k)) {
        assert!(prj.resolve(kind, "K1").is_none(), "{kind}");
        assert!(prj.resolve(kind, "user:k").is_none(), "{kind}");
        assert!(prj.shadowed(kind, "user:k").is_none(), "{kind}");
        assert!(prj.refuse_shadowed(kind, "user:k").is_ok(), "{kind}");
    }
    assert_eq!(prj.resolve("plot_frame", "F").unwrap().standard, "iec");
    assert!(HELD.iter().all(|k| KINDS.contains(k)));
}

#[test]
fn fields_and_kinds_of_a_newer_version_are_kept() {
    let value = json!({
        "order": ["iec"],
        "kinds": { "part": ["iec"] },
        "colours": { "iec": "blue" },
        "libraries": { "iec": { "plot_frame": [{ "name": "F" }], "symbol": [{ "key": "user:k" }] } },
    });
    let standards: Standards = serde_json::from_value(value.clone()).unwrap();
    assert_eq!(standards.libraries["iec"].plot_frame.len(), 1);
    let back = serde_json::to_value(&standards).unwrap();
    assert_eq!(back["colours"], value["colours"]);
    assert_eq!(back["kinds"], value["kinds"]);
    assert_eq!(back["libraries"]["iec"]["symbol"], value["libraries"]["iec"]["symbol"]);
    assert_eq!(serde_json::from_value::<Standards>(back).unwrap(), standards);
}

#[test]
fn the_first_standard_of_the_list_that_has_the_key_wins() {
    let mut prj = with_general(library("general"));
    prj.standards.libraries.insert("nfpa".into(), library("nfpa"));
    prj.standards.libraries.insert("acme".into(), Library { plot_frame: library("acme").plot_frame, ..Default::default() });
    prj.standards.order = vec!["acme".into(), "nfpa".into()];
    assert_eq!(prj.resolve("plot_frame", "user:k").unwrap().standard, "acme");
    assert_eq!(prj.resolve("macro", "user:k").unwrap().standard, "nfpa");
    assert_eq!(prj.library_plot_frame("user:k").unwrap().title_block, "acme");
    // The list of a kind: each key once, as it resolves.
    let macros = prj.resolved_items("macro", |s| s.macros, |m| &m.name);
    assert_eq!(macros.len(), 1);
    assert_eq!(macros[0].description, "nfpa");
    // Switching standards is editing the list: the frames resolve again at once.
    prj.standards.order = vec!["nfpa".into(), "acme".into()];
    assert_eq!(prj.library_plot_frame("user:k").unwrap().title_block, "nfpa");
    prj.standards.order.clear();
    assert_eq!(prj.library_plot_frame("user:k").unwrap().title_block, "general");
}

#[test]
fn generals_items_stay_as_they_are_while_no_standard_has_their_key() {
    let mut prj = with_general(library("general"));
    let twice: PanelMacro = serde_json::from_value(json!({ "name": "twice", "description": "first" })).unwrap();
    prj.layout.macros.push(twice.clone());
    prj.layout.macros.push(PanelMacro { description: "second".into(), ..twice });
    let iec_only: PanelMacro = serde_json::from_value(json!({ "name": "iec-only" })).unwrap();
    let mut iec = library("iec");
    iec.macros.push(iec_only);
    prj.standards.libraries.insert("iec".into(), iec);
    prj.standards.order = vec!["iec".into()];
    let names: Vec<(&str, &str)> = prj.resolved_items("macro", |s| s.macros, |m| &m.name).into_iter().map(|m| (m.name.as_str(), m.description.as_str())).collect();
    // user:k of IEC in General's place, both of General's "twice", then what IEC alone has.
    assert_eq!(names, [("user:k", "iec"), ("twice", "first"), ("twice", "second"), ("iec-only", "")]);
}

#[test]
fn a_pinned_item_stays_when_a_standard_in_front_gains_its_key() {
    let mut prj = with_general(library("general"));
    prj.standards.libraries.insert("nfpa".into(), library("nfpa"));
    prj.standards.order = vec!["acme".into(), "nfpa".into()];
    prj.standards.pins.entry("plot_frame".into()).or_default().insert("user:k".into(), "nfpa".into());
    prj.standards.pins.entry("macro".into()).or_default().insert("user:k".into(), GENERAL.into());
    assert_eq!(prj.resolve("plot_frame", "user:k"), Some(Resolved { standard: "nfpa", pinned: true }));
    // ACME, in front of NFPA, gains the same frame and macro: the pinned ones stay.
    prj.standards.libraries.insert("acme".into(), library("acme"));
    assert_eq!(prj.resolve("plot_frame", "user:k"), Some(Resolved { standard: "nfpa", pinned: true }));
    assert_eq!(prj.library_plot_frame("user:k").unwrap().title_block, "nfpa");
    assert_eq!(prj.resolved_items("macro", |s| s.macros, |m| &m.name)[0].description, "general");
    assert!(prj.refuse_shadowed("macro", "user:k").is_ok());
    // What is not pinned follows the list.
    assert_eq!(prj.resolved_items("page_template", |s| s.page_template, |t| &t.name)[0].description, "acme");
    // A pin to a standard that lost the item falls back to the list.
    prj.standards.libraries.get_mut("nfpa").unwrap().plot_frame.clear();
    assert_eq!(prj.resolve("plot_frame", "user:k"), Some(Resolved { standard: "acme", pinned: false }));
    assert_eq!(prj.library_plot_frame("user:k").unwrap().title_block, "acme");
}

#[test]
fn a_pin_to_a_standard_outside_the_list_counts_for_nothing() {
    let mut prj = with_general(library("general"));
    prj.standards.libraries.insert("nfpa".into(), library("nfpa"));
    prj.standards.libraries.insert("iec".into(), library("iec"));
    prj.standards.order = vec!["iec".into()];
    prj.standards.pins.entry("plot_frame".into()).or_default().insert("user:k".into(), "nfpa".into());
    // Every path gives the frame of IEC: the lookup and the list of frames.
    assert_eq!(prj.resolve("plot_frame", "user:k"), Some(Resolved { standard: "iec", pinned: false }));
    assert_eq!(prj.library_plot_frame("user:k").unwrap().title_block, "iec");
    assert_eq!(prj.resolved_items("plot_frame", |s| s.plot_frame, |f| &f.name)[0].title_block, "iec");
    assert_eq!(prj.standards.pin("plot_frame", "user:k"), None);
    // With NFPA in the list the pin counts again.
    prj.standards.order.push("nfpa".into());
    assert_eq!(prj.resolve("plot_frame", "user:k"), Some(Resolved { standard: "nfpa", pinned: true }));
    assert_eq!(prj.resolved_items("plot_frame", |s| s.plot_frame, |f| &f.name)[0].title_block, "nfpa");
}

#[test]
fn used_items_of_standards_further_down_are_listed() {
    let mut prj = with_general(library("general"));
    let frames = |names: &[&str]| -> Library { serde_json::from_value(json!({ "plot_frame": names.iter().map(|n| json!({ "name": n })).collect::<Vec<Value>>() })).unwrap() };
    prj.standards.libraries.insert("nfpa".into(), frames(&["A3"]));
    prj.standards.libraries.insert("iec".into(), frames(&["A3", "A4", "A5"]));
    prj.standards.order = vec!["nfpa".into(), "iec".into()];
    // Nothing used: nothing listed, though IEC's A4 and A5 come from further down.
    assert!(prj.lower_standard_items(&BTreeSet::new()).is_empty());
    let used: BTreeSet<(&str, String)> = [("plot_frame", "A4".to_string()), ("plot_frame", "A3".to_string()), ("plot_style_table", ONE.to_string())].into();
    // NFPA is the first with plot frames: the A4 of IEC is listed; the A3 of NFPA and the unused A5 not.
    assert_eq!(prj.lower_standard_items(&used), vec![Lower { kind: "plot_frame", key: "A4".into(), standard: "iec", first: "nfpa" }]);
    // Pinned on purpose: not listed.
    prj.standards.pins.entry("plot_frame".into()).or_default().insert("A4".into(), "iec".into());
    assert!(prj.lower_standard_items(&used).is_empty());
    // Pinned to General, which has no A4: the frame comes from IEC as the user chose, not listed either.
    prj.standards.pins.entry("plot_frame".into()).or_default().insert("A4".into(), GENERAL.into());
    assert_eq!(prj.resolve("plot_frame", "A4").unwrap().standard, "iec");
    assert!(prj.lower_standard_items(&used).is_empty());
    // A list without IEC: nothing comes from further down.
    prj.standards.pins.clear();
    prj.standards.order = vec!["nfpa".into()];
    assert!(prj.lower_standard_items(&used).is_empty());
}

#[test]
fn a_project_without_standards_loads_resolves_and_writes_as_before() {
    let mut prj = with_general(library("general"));
    let json = serde_json::to_value(&prj).unwrap();
    assert!(json.get("standards").is_none(), "General alone writes nothing");
    assert_eq!(prj.file_format(), FORMAT);
    let back: Project = serde_json::from_value(json).unwrap();
    assert!(back.standards.is_default());
    assert_eq!(back.standards.list("plot_frame"), [GENERAL]);
    lookups_from(&back, GENERAL);
    // A list naming standards that hold nothing changes no lookup, and older builds read it.
    prj.standards.order = vec!["iec".into()];
    lookups_from(&prj, GENERAL);
    assert_eq!(prj.file_format(), FORMAT);
    // With items in a standard, they round-trip, in the format older builds refuse.
    prj.standards.libraries.insert("iec".into(), library("iec"));
    prj.standards.pins.entry("macro".into()).or_default().insert("user:k".into(), GENERAL.into());
    assert_eq!(prj.file_format(), STANDARDS_FORMAT);
    assert!(prj.to_json().contains(&format!("\"format\": {STANDARDS_FORMAT},")));
    let back: Project = serde_json::from_value(serde_json::to_value(&prj).unwrap()).unwrap();
    assert_eq!(back.standards, prj.standards);
}

#[test]
fn names_of_standards_are_folder_names() {
    assert_eq!(Standards::name(" NFPA ").as_deref(), Some("nfpa"));
    assert_eq!(Standards::name("acme-2").as_deref(), Some("acme-2"));
    assert_eq!(Standards::name("iec.61346").as_deref(), Some("iec.61346"));
    assert_eq!(Standards::name("console").as_deref(), Some("console"));
    for bad in ["", " ", "a/b", "..", "a b", "iec.", ".iec", "con", "NUL", "aux.json", "com1", "lpt9.txt", "com\u{b9}", "lpt\u{b3}.txt", "\u{e9}t\u{e9}", "\u{212a}elvin"] {
        assert!(Standards::name(bad).is_none(), "{bad}");
    }
    let s = Standards { order: vec!["acme".into(), GENERAL.into(), "acme".into(), "iec".into()], ..Default::default() };
    assert_eq!(s.list("plot_frame"), ["acme", "iec", GENERAL]);
}

#[test]
fn the_kinds_are_those_of_the_library_files() {
    let kinds: Vec<&str> = Project::default().library_keys().iter().map(|(kind, _)| *kind).collect();
    assert_eq!(KINDS.to_vec(), kinds);
}
