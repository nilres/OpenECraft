use super::*;
use crate::model::{wiring::WiringMark, DeviceData, Project};

#[test]
fn a_key_by_id_is_the_mark_and_digits_with_a_pin() {
    assert_eq!(key_id("~17"), Some((17, None)));
    assert_eq!(key_id("~17:A1"), Some((17, Some("A1"))));
    assert_eq!(key_id("~17:A1:2"), Some((17, Some("A1:2"))), "a pin may hold a colon");
    for text in ["-K1", "-K1:1", "~", "~:A1", "~K1", "~17a", "~0", "~-1", "?17", "~99999999999999999999999"] {
        assert_eq!(key_id(text), None, "{text}");
    }
    for (id, pin) in [(17, None), (u64::MAX, Some("A1")), (1, Some(""))] {
        assert_eq!(key_id(&id_key(id, pin)), Some((id, pin)));
    }
}

#[test]
fn a_reference_reads_both_forms_and_writes_the_text() {
    let read = |json: &str| serde_json::from_str::<DeviceText>(json).unwrap();
    let text = read(r#""-K1:3""#);
    assert_eq!((text.as_str(), text.id()), ("-K1:3", None));
    for (json, waiting) in [(r#"{"id": 17, "pin": "A1"}"#, "?17:A1"), (r#"{"id": 17}"#, "?17"), (r#""~17:A1""#, "?17:A1"), (r#""~17""#, "?17")] {
        let by_id = read(json);
        assert_eq!((by_id.as_str(), by_id.id()), (waiting, Some(17)), "{json}");
    }
    assert_eq!(serde_json::to_string(&text).unwrap(), r#""-K1:3""#, "written as text");
    assert!(serde_json::from_str::<DeviceText>(r#"{"pin": "A1"}"#).is_err());
    assert!(serde_json::from_str::<DeviceText>(r#"{"id": 0}"#).is_err());
    let cable: CableText = serde_json::from_str(r#"{"id": 9}"#).unwrap();
    assert_eq!((cable.as_str(), cable.id()), ("?9", Some(9)));
    assert!(serde_json::from_str::<CableText>(r#"{"id": 9, "pin": "1"}"#).is_err(), "a cable has no pins");
}

#[test]
fn a_route_key_reads_its_ends_or_its_cable_by_id() {
    let read = |json: &str| serde_json::from_str::<RouteText>(json).unwrap();
    let both = read(r#""~17:A1|~23:B2""#);
    assert_eq!((both.as_str(), both.reference().ends.map(|e| e.0)), ("?17:A1|?23:B2", [17, 23]));
    let hose = read(r#""hose:-K1:1|~23:B2""#);
    assert_eq!((hose.as_str(), hose.reference().ends.map(|e| e.0)), ("hose:-K1:1|?23:B2", [0, 23]));
    let cable = read(r#""~9""#);
    assert_eq!((cable.as_str(), cable.reference().cable.0), ("?9", 9));
    let text = read(r#""-K1:1|-K2:2""#);
    assert_eq!((text.as_str(), text.id()), ("-K1:1|-K2:2", None));
}

/// A project file that names devices by id (the store form of roadmap 2.2b PR 5) reads as the
/// one that names them by tag: the rows of the device tables, the connection points and route
/// keys, also as map keys. An id the project lacks keeps `?<id>`.
#[test]
fn a_project_read_by_id_names_its_devices_by_tag() {
    let mut prj = Project::default();
    prj.names.insert("-K1".into(), 77);
    prj.devices.insert("-K1".into(), DeviceData { description: "Pump".into(), ..Default::default() });
    prj.wiring_marks = vec![WiringMark { from: "-K1:1".into(), to: "-K1:2".into(), ..Default::default() }; 2];
    let text = prj.to_json();
    let mut v: serde_json::Value = serde_json::from_str(&text).unwrap();
    // The store form keys the row by the id (layout 9).
    assert!(v["devices"].get("~77").is_some() && v["devices"].get("-K1").is_none(), "{}", v["devices"]);
    v["wiring_marks"][0]["from"] = serde_json::json!({ "id": 77, "pin": "1" });
    v["wiring_marks"][0]["to"] = "~77:2".into();
    v["wiring_marks"][1]["to"] = serde_json::json!({ "id": 99, "pin": "2" });
    let back = Project::read_json(&v.to_string()).unwrap();
    assert_eq!(back.devices.get("-K1").map(|d| d.description.as_str()), Some("Pump"));
    let ends = |m: &WiringMark| [(m.from.to_string(), m.from.id()), (m.to.to_string(), m.to.id())];
    assert_eq!(ends(&back.wiring_marks[0]), [("-K1:1".to_string(), Some(77)), ("-K1:2".to_string(), Some(77))]);
    assert_eq!(back.wiring_marks[1].to.as_str(), "?99:2");
    let plain = Project::read_json(&text).unwrap();
    assert_eq!((plain.devices, plain.wiring_marks[0].clone()), (back.devices, back.wiring_marks[0].clone()));
}

/// A project with bound holders of each kind: a symbol, a wire of a cable, a wiring mark, an enclosure
/// with a panel item, a harness end and a cable accessory; `-K9` gets its row when it is written.
fn held() -> Project {
    use crate::model::{field::Accessory, harness::{End, Harness}, panel::{Enclosure, PanelItem}, Cable, Page, PageKind, SymbolInst, Wire};
    let mut prj = Project::default();
    prj.pages.clear();
    prj.names.insert("-K1".into(), 77);
    prj.devices.insert("-K1".into(), DeviceData::default());
    prj.cables.push(Cable { id: 90, tag: "-W1".into(), ..Default::default() });
    let mut pg = Page::new(1, "1", "", PageKind::Schematic);
    pg.symbols = vec![SymbolInst { id: 5, tag: "-K1".into(), ..Default::default() }, SymbolInst { id: 6, tag: "-K9".into(), ..Default::default() }];
    pg.wires.push(Wire { id: 7, cable: "-W1".into(), ..Default::default() });
    prj.pages.push(pg);
    prj.wiring_marks = vec![WiringMark { from: "-K1:1".into(), to: "-K9:2".into(), ..Default::default() }];
    let item = PanelItem { id: 9, tag: "-K9".into(), owner_device: "-K1".into(), ..Default::default() };
    prj.layout.enclosures.push(Enclosure { id: 8, device_tag: "-K1".into(), items: vec![item], ..Default::default() });
    prj.harnesses.push(Harness { id: 91, tag: "-WH1".into(), ends: vec![End { device: "-K1".into(), ..Default::default() }], ..Default::default() });
    prj.field.accessories.push(Accessory { id: 92, cable: "-W1".into(), at: "-K1".into(), ..Default::default() });
    prj.bind_devices();
    prj
}

/// The store form (roadmap 2.2b PR 5c) names the device or cable of a bound holder by its id, a cable
/// and a harness by their rows of the names alone, and reads back as the project, bound; the exchange
/// form keeps every text.
#[test]
fn the_store_form_names_bound_holders_by_id() {
    let prj = held();
    let v: serde_json::Value = serde_json::from_str(&prj.to_json()).unwrap();
    let by_id = |id: u64| serde_json::json!({ "id": id });
    let k9 = prj.complete().names.get("-K9").copied().unwrap();
    let (pg, enc) = (&v["pages"][0], &v["layout"]["enclosures"][0]);
    assert_eq!([&pg["symbols"][0]["tag"], &pg["symbols"][1]["tag"], &pg["wires"][0]["cable"]], [&by_id(77), &by_id(k9), &by_id(90)]);
    assert_eq!([&v["wiring_marks"][0]["from"], &v["wiring_marks"][0]["to"]], [&serde_json::json!({ "id": 77, "pin": "1" }), &serde_json::json!({ "id": k9, "pin": "2" })]);
    assert_eq!([&enc["device_tag"], &enc["items"][0]["tag"], &enc["items"][0]["owner_device"]], [&by_id(77), &by_id(k9), &by_id(77)]);
    assert_eq!([&v["harnesses"][0]["ends"][0]["device"], &v["field"]["accessories"][0]["at"], &v["field"]["accessories"][0]["cable"]], [&by_id(77), &by_id(77), &by_id(90)]);
    let back = Project::read_json(&prj.to_json()).unwrap();
    assert!(back == *prj.complete());
    assert_eq!((back.cables[0].tag.as_str(), back.harnesses[0].tag.as_str()), ("-W1", "-WH1"));
    assert_eq!((back.pages[0].symbols[0].device.id(), back.pages[0].wires[0].cable_ref.id(), back.layout.enclosures[0].items[0].owner.id()), (Some(77), Some(90), Some(77)));
    assert_eq!(back.to_json(), prj.to_json());
    let x = serde_json::to_value(&prj).unwrap();
    let texts = [&x["pages"][0]["symbols"][0]["tag"], &x["pages"][0]["wires"][0]["cable"], &x["wiring_marks"][0]["from"], &x["layout"]["enclosures"][0]["items"][0]["owner_device"], &x["cables"][0]["tag"]];
    assert_eq!(texts, ["-K1", "-W1", "-K1:1", "-K1", "-W1"].map(serde_json::Value::from).each_ref(), "the exchange form");
}

/// A text set without its setter (still bound to the id of another tag) is written as its own tag: the
/// text decides, not the id it was bound to.
#[test]
fn a_holder_whose_text_is_not_the_tag_of_its_id_keeps_its_text() {
    let mut prj = held();
    prj.pages[0].symbols[0].tag = "-K2".into();
    assert_eq!(prj.pages[0].symbols[0].device.id(), Some(77));
    let back = Project::read_json(&prj.to_json()).unwrap();
    assert_eq!(back.pages[0].symbols[0].tag, "-K2");
    assert_ne!(back.pages[0].symbols[0].device.id(), Some(77));
}

/// The merge driver reads and writes a page alone: an id it read (the text waiting for its tag) is
/// written as the id again.
#[test]
fn a_page_read_alone_writes_its_ids_again() {
    use crate::model::{structure_refs, Page};
    let prj = held();
    let v: serde_json::Value = serde_json::from_str(&prj.to_json()).unwrap();
    let pg: Page = serde_json::from_value(v["pages"][0].clone()).unwrap();
    assert_eq!((pg.symbols[0].tag.as_str(), pg.symbols[0].device.id()), ("?77", Some(77)));
    let again = structure_refs::store_form(&structure_refs::rows_of_file(&pg), || structure_refs::pages_scope(|| serde_json::to_value(&pg).unwrap()));
    assert_eq!(again["symbols"][0]["tag"], serde_json::json!({ "id": 77 }));
}

/// Merged files with two rows of one name (plan 2.2, decision 10): the lower id stays, and what the files name by
/// the other one is that device too.
#[test]
fn a_holder_named_by_the_id_of_a_joined_row_shows_the_tag() {
    let mut v: serde_json::Value = serde_json::from_str(&held().to_json()).unwrap();
    v["names"].as_array_mut().unwrap().push(serde_json::json!({ "id": 99, "name": "-K1" }));
    v["pages"][0]["symbols"][0]["tag"] = serde_json::json!({ "id": 99 });
    v["wiring_marks"][0]["from"] = serde_json::json!({ "id": 99, "pin": "1" });
    v["layout"]["enclosures"][0]["device_tag"] = serde_json::json!({ "id": 99 });
    let back = Project::read_json(&v.to_string()).unwrap();
    assert_eq!((back.names.get("-K1"), back.names.tag_of(99)), (Some(&77), None));
    let symbol = &back.pages[0].symbols[0];
    assert_eq!((symbol.tag.as_str(), symbol.device.id()), ("-K1", Some(77)));
    assert_eq!((back.wiring_marks[0].from.as_str(), back.wiring_marks[0].from.id()), ("-K1:1", Some(77)));
    assert_eq!(back.layout.enclosures[0].device_tag, "-K1");
}

/// A row a merge kept for the files that name it: the device is there again with its id, the cable is a name
/// without a cable; one nothing names is no device.
#[test]
fn a_holder_of_a_removed_row_shows_the_tag() {
    let mut v: serde_json::Value = serde_json::from_str(&held().to_json()).unwrap();
    v["names"].as_array_mut().unwrap().iter_mut().filter(|n| n["id"] == 77 || n["id"] == 90).for_each(|n| n["removed"] = true.into());
    v["names"].as_array_mut().unwrap().push(serde_json::json!({ "id": 98, "name": "-K98", "removed": true }));
    v["cables"] = serde_json::json!([]);
    let back = Project::read_json(&v.to_string()).unwrap();
    assert_eq!((back.pages[0].symbols[0].tag.as_str(), back.names.get("-K1")), ("-K1", Some(&77)));
    assert_eq!(back.wiring_marks[0].from.as_str(), "-K1:1");
    let wire = &back.pages[0].wires[0];
    assert_eq!((wire.cable.as_str(), wire.cable_ref.id()), ("-W1", None));
    assert!(!back.names.contains_key("-K98"));
    assert!(!back.to_json().contains("\"removed\": true"), "the next save has no such row");
}

/// Reading refuses an id two cables have, so the store form does not name them by it.
#[test]
fn cables_that_share_an_id_are_named_by_their_tags() {
    let mut prj = held();
    prj.cables.push(crate::model::Cable { id: 90, tag: "-W2".into(), ..Default::default() });
    let mut other = prj.pages[0].wires[0].clone();
    (other.id, other.cable) = (11, "-W2".into());
    prj.pages[0].wires.push(other);
    let back = Project::read_json(&prj.to_json()).unwrap();
    assert_eq!(back.pages[0].wires.iter().map(|w| w.cable.as_str()).collect::<Vec<_>>(), ["-W1", "-W2"]);
}

/// The items of a 3D macro are no holders of the devices of the project: an imported one keeps its text.
#[test]
fn the_items_of_a_macro_keep_their_texts() {
    use crate::model::panel::{PanelItem, PanelMacro};
    let mut prj = held();
    prj.layout.macros.push(PanelMacro { name: "m".into(), items: vec![PanelItem { id: 12, tag: "-K1".into(), ..Default::default() }], ..Default::default() });
    let back = Project::read_json(&prj.to_json()).unwrap();
    assert_eq!(back.layout.macros[0].items[0].tag, "-K1");
}

/// Two branches that each added a device of one name: its data is that of the id that keeps the name, whatever the
/// order of the ids as texts; the other row stays under its id for `verify`.
#[test]
fn the_row_of_the_id_that_keeps_the_name_is_the_data_of_the_device() {
    let mut v: serde_json::Value = serde_json::from_str(&held().to_json()).unwrap();
    v["names"].as_array_mut().unwrap().push(serde_json::json!({ "id": 105, "name": "-K1" }));
    v["devices"] = serde_json::json!({ "~105": { "description": "Second" }, "~77": { "description": "First" } });
    let back = Project::read_json(&v.to_string()).unwrap();
    let description = |tag: &str| back.devices.get(tag).map(|d| d.description.as_str());
    assert_eq!((description("-K1"), description("?105")), (Some("First"), Some("Second")));
}
