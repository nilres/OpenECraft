//! Lists of values: one definition that gives a value for every part of every entry.
use openecraft_core::block_format::{self, lists, queries::BlockValues};
use openecraft_core::model::properties::{DataType, FormatDef, ObjectClass, PropDef};
use openecraft_core::model::{PlacedProp, Project};
use openecraft_core::properties::{self, define, display, get, keys_of, valid_key, Object, Origin};
use openecraft_core::{props, schema};

const IO: &str = "each point in sort(device_functions[plc.address <> \"\"], plc.address)\naddress:      point.plc.address\ndescription:  point.function.function_text\nlocation:     link(point.function.position, point)";
const WIRING: &str = "each point in connection_points\neach t in point.target\nkey: point.name\ndevice: t.device.tag\nfrom: point.name";

fn station() -> Project {
    openecraft_core::sample::example("pump_station").unwrap()
}

fn card(prj: &Project) -> Object {
    let tag = prj.all_tags().into_iter().find(|t| t.contains("CAB1-A1")).expect("the card");
    Object::Device(tag)
}

fn list(key: &str, class: ObjectClass, text: &str) -> PropDef {
    PropDef { key: key.into(), name: "Points".into(), class, format: FormatDef { text: text.into(), ..Default::default() }, ..Default::default() }
}

fn with_io() -> (Project, Object) {
    let mut prj = station();
    define(&mut prj, list("user.io", ObjectClass::Device, IO)).unwrap();
    let a1 = card(&prj);
    (prj, a1)
}

#[test]
fn one_definition_gives_the_texts_of_every_point_of_a_card() {
    let (prj, a1) = with_io();
    let row = |n: usize| ["address", "description", "location"].map(|p| get(&prj, &a1, &format!("user.io[{n}].{p}")));
    assert_eq!(row(1), ["I0.0", "Pump 1 ready", "=P1+CAB1/3.2.2"]);
    assert_eq!(row(2), ["I0.1", "Pump 1 running", "=P1+CAB1/3.2.3"]);
    let d = properties::def(&prj, "user.io").unwrap();
    let n = lists::entries(&prj, &a1, d).unwrap().len();
    assert!(row(n)[0].len() > 1);
    // An entry the card does not have is empty, no error.
    assert_eq!(row(n + 1), ["", "", ""]);
    assert_eq!(block_format::error(&prj, &a1, &format!("user.io[{}].address", n + 1)), None);
    // As many keys as points, in the order of the parts.
    let keys: Vec<String> = keys_of(&prj, &a1, false, true).into_iter().map(|(k, _)| k).filter(|k| k.starts_with("user.io")).collect();
    assert_eq!(keys.len(), 3 * n);
    assert_eq!(keys[..4], ["user.io[1].address", "user.io[1].description", "user.io[1].location", "user.io[2].address"]);
    assert_eq!(d.title_of("user.io[2].address"), "Points [2].address");
}

#[test]
fn only_a_key_the_list_can_have_is_a_property() {
    let (mut prj, a1) = with_io();
    for good in ["user.io[1].address", "user.io[99].location"] {
        assert!(valid_key(&prj, good).is_some(), "{good}");
    }
    for bad in ["user.io", "user.io[1]", "user.io[0].address", "user.io[1].other", "user.io[1, 2].address", "user.io.address", "device.name[1].address"] {
        assert!(valid_key(&prj, bad).is_none(), "{bad}");
        assert_eq!(get(&prj, &a1, bad), if bad == "user.io" || (bad.starts_with("user.io[") && !bad.starts_with("user.io[0")) { "#ERR" } else { "" }, "{bad}");
    }
    // Nothing is stored at an entry.
    assert!(properties::set(&mut prj, &a1, "user.io[1].address", "x").is_err());
    assert!(properties::set_project_default(&mut prj, "user.io[1].address", "x").is_err());
    assert_eq!(properties::origin(&prj, &a1, "user.io[1].address"), Origin::Model);
}

#[test]
fn every_step_is_counted_and_entries_have_the_names_of_their_key() {
    let mut prj = station();
    define(&mut prj, list("user.wiring", ObjectClass::Device, WIRING)).unwrap();
    let motor = openecraft_core::schema::path::objects(&prj, ObjectClass::Device)
        .into_iter()
        .find(|o| lists::entries(&prj, o, properties::def(&prj, "user.wiring").unwrap()).is_ok_and(|e| e.len() > 2))
        .expect("a wired device");
    let d = properties::def(&prj, "user.wiring").unwrap();
    let all = lists::entries(&prj, &motor, d).unwrap();
    assert!(all.iter().all(|at| at.len() == 2));
    for key in lists::keys(&prj, &motor, d) {
        assert!(valid_key(&prj, &key).is_some(), "{key}");
        let part = block_format::error(&prj, &motor, &key);
        assert_eq!(part, None, "{key}");
    }
    // By name and by position it is the same entry.
    let named = all.iter().find_map(|at| if let openecraft_core::format_lang::At::Name(n) = &at[0] { Some(n.clone()) } else { None }).expect("a named point");
    let from = get(&prj, &motor, &format!("user.wiring[\"{named}\", 1].from"));
    assert_eq!(from, named);
    assert!((1..20).any(|i| get(&prj, &motor, &format!("user.wiring[{i}, 1].from")) == named));
    assert_eq!(get(&prj, &motor, "user.wiring[\"no such\", 1].from"), "");
}

#[test]
fn a_renamed_property_is_followed_by_the_list_and_by_what_shows_it() {
    let mut prj = station();
    define(&mut prj, PropDef { key: "user.note".into(), name: "Note".into(), class: ObjectClass::Function, ..Default::default() }).unwrap();
    define(&mut prj, list("user.io", ObjectClass::Device, "each point in sort(device_functions[plc.address <> \"\"], plc.address)\naddress: point.plc.address\nnote: point.user.note & \"!\"")).unwrap();
    let a1 = card(&prj);
    let id = prj.pages.iter().flat_map(|p| p.symbols.iter()).find(|s| matches!(&a1, Object::Device(t) if *t == s.tag)).unwrap().id;
    for pg in &mut prj.pages {
        for s in pg.symbols.iter_mut().filter(|s| s.id == id) {
            s.props.push(PlacedProp { key: "user.io[1].note".into(), ..Default::default() });
        }
    }
    let first = prj.pages.iter().flat_map(|p| p.symbols.iter()).find(|s| s.label == "I0.0").unwrap().id;
    properties::set(&mut prj, &Object::Function(first), "user.note", "hello").unwrap();
    assert_eq!(get(&prj, &a1, "user.io[1].note"), "hello!");
    let of = |prj: &Project, key: &str| properties::def(prj, key).unwrap().id;
    let note = of(&prj, "user.note");
    schema::rename(&mut prj, note, "user.remark").unwrap();
    let text = &properties::def(&prj, "user.io").unwrap().format.text;
    assert!(text.contains("note: point.user.remark & \"!\"") || text.contains("note: point.remark & \"!\""), "{text}");
    let io = of(&prj, "user.io");
    schema::rename(&mut prj, io, "user.points").unwrap();
    assert_eq!(get(&prj, &a1, "user.points[1].note"), "hello!");
    let placed = |prj: &Project| prj.pages.iter().flat_map(|p| p.symbols.iter()).find(|s| s.id == id).unwrap().props.iter().map(|p| p.key.clone()).collect::<Vec<_>>();
    assert!(placed(&prj).contains(&"user.points[1].note".to_string()));
    // Saved and read again it is the same.
    let again = Project::from_json(&prj.to_json()).unwrap();
    assert_eq!(get(&again, &a1, "user.points[1].note"), "hello!");
    properties::undefine(&mut prj, "user.points").unwrap();
    assert!(!placed(&prj).iter().any(|k| k.starts_with("user.points")));
}

#[test]
fn only_what_is_shown_is_computed_and_the_points_are_counted_once() {
    let (mut prj, a1) = with_io();
    let Object::Device(tag) = &a1 else { unreachable!() };
    let (pi, si) = prj.pages.iter().enumerate().find_map(|(i, p)| Some((i, p.symbols.iter().position(|s| s.tag == *tag)?))).unwrap();
    prj.pages[pi].symbols[si].props = (1..=3).map(|n| PlacedProp { key: format!("user.io[{n}].address"), ..Default::default() }).collect();
    let before = lists::computed();
    {
        let _kept = lists::keep(&prj);
        let s = &prj.pages[pi].symbols[si];
        let texts: Vec<String> = s.props.iter().map(|pp| props::text(&prj, pi, s, pp)).collect();
        assert_eq!(texts, ["I0.0", "I0.1", "I0.2"]);
    }
    let after = lists::computed();
    assert_eq!((after.0 - before.0, after.1 - before.1), (1, 3));
    // Without anything kept each read counts again: nothing goes stale.
    get(&prj, &a1, "user.io[1].address");
    assert_eq!(lists::computed().0 - after.0, 1);
}

#[test]
fn a_kept_value_is_computed_again_only_when_something_it_read_changed() {
    let (mut prj, a1) = with_io();
    let mut values = BlockValues::new();
    values.sync(&prj);
    assert_eq!(values.get(&prj, &a1, "user.io[1].description"), "Pump 1 ready");
    let n = values.computed();
    prj.pages[0].description = "Another text".into();
    values.sync(&prj);
    values.get(&prj, &a1, "user.io[1].description");
    assert_eq!(values.computed(), n);
    let id = prj.pages.iter().flat_map(|p| p.symbols.iter()).find(|s| s.label == "I0.0").unwrap().id;
    properties::set(&mut prj, &Object::Function(id), "function.function_text", "Pump 1 prepared").unwrap();
    values.sync(&prj);
    assert_eq!(values.get(&prj, &a1, "user.io[1].description"), "Pump 1 prepared");
    // A point that is gone moves the others up.
    prj.pages.iter_mut().flat_map(|p| p.symbols.iter_mut()).find(|s| s.id == id).unwrap().label.clear();
    values.sync(&prj);
    assert_eq!(values.get(&prj, &a1, "user.io[1].description"), display(&prj, &a1, "user.io[1].description"));
    assert_eq!(values.get(&prj, &a1, "user.io[1].address"), "I0.1");
}

#[test]
fn the_parts_of_an_entry_have_their_links() {
    let (prj, a1) = with_io();
    let rich = block_format::parts(&prj, &a1, "user.io[1].location").expect("a link");
    assert_eq!(rich.text(), "=P1+CAB1/3.2.2");
    assert!(block_format::parts(&prj, &a1, "user.io[1].address").is_none());
}

#[test]
fn a_list_is_checked_before_it_is_saved() {
    let mut prj = station();
    let check = |text: &str| block_format::check(&prj, ObjectClass::Device, text).errors;
    assert_eq!(check(IO), Vec::<String>::new());
    assert_eq!(check(WIRING), Vec::<String>::new());
    assert_eq!(check("each p in connection_points\na: p.nonsense"), ["Unknown property nonsense in the format"]);
    assert_eq!(check("each p in nonsense\na: 1").len(), 1);
    assert!(block_format::check(&prj, ObjectClass::Device, IO).cost > 0);
    assert!(define(&mut prj, list("user.a", ObjectClass::Device, "each p in target")).unwrap_err().contains("no part"));
    let number = PropDef { ty: DataType::Integer, ..list("user.a", ObjectClass::Device, IO) };
    assert!(define(&mut prj, number).is_err());
    // What does not lead to objects says so where it is shown.
    define(&mut prj, list("user.a", ObjectClass::Device, "each p in device.tag\na: 1")).unwrap();
    let a1 = card(&prj);
    assert_eq!(get(&prj, &a1, "user.a[1].a"), "#ERR");
    assert_eq!(block_format::error(&prj, &a1, "user.a[1].a").unwrap(), "device.tag does not lead to a set of objects");
}

/// A project with a module of four channels on one symbol, and that symbol.
fn module() -> (Project, u64) {
    let mut prj = station();
    let channel = |i: u16| openecraft_core::symbols::PlcChannelDef { key: format!("c{i}"), index: i, input: Some(true), designation: format!("DI{i}"), ..Default::default() };
    prj.symbols.push(openecraft_core::symlib::UserSymbol { key: "user:module4".into(), func: openecraft_core::symbols::Func::Plc, plc_channels: (0..4).map(channel).collect(), ..Default::default() });
    let id = prj.new_id();
    let s = openecraft_core::model::SymbolInst { id, sym: "user:module4".into(), tag: "-A9".into(), pos: openecraft_core::geom::p(100.0, 100.0), ..Default::default() };
    // A page of the schematic: only those are analysed.
    let page = prj.pages.iter().position(|p| prj.analysed(p)).unwrap();
    prj.pages[page].symbols.push(s);
    (prj, id)
}

#[test]
fn the_channels_of_a_complete_module_keep_their_rows() {
    let (mut prj, id) = module();
    define(&mut prj, list("user.ch", ObjectClass::Device, "each c in channels\naddress: c.address\nname: link(c.name, c)\ncomment: c.comment")).unwrap();
    let a9 = Object::Device("-A9".into());
    let channels = prj.symbol("user:module4").unwrap().plc_channels.len();
    openecraft_core::model::plc_hw::bindings::set(&mut prj, id, 2, "address", "I7.2").unwrap();
    let d = properties::def(&prj, "user.ch").unwrap();
    assert_eq!(lists::entries(&prj, &a9, d).unwrap().len(), channels);
    assert_eq!(["1", "2", "3", "4"].map(|n| get(&prj, &a9, &format!("user.ch[{n}].address"))), ["", "", "I7.2", ""]);
    assert!(block_format::parts(&prj, &a9, "user.ch[3].name").is_some_and(|r| !r.is_empty()));
    assert_eq!(block_format::evaluate_text(&prj, &Object::Function(id), "count(channels)").unwrap().value.text(), channels.to_string());
    assert_eq!(block_format::evaluate_text(&prj, &a9, "channels[address = \"I7.2\"].device.tag").unwrap().value.text(), "-A9");
}

#[test]
fn all_entries_are_placed_at_once_and_again_only_what_is_missing() {
    let (prj, a1) = with_io();
    let Object::Device(tag) = &a1 else { unreachable!() };
    let (pi, si) = prj.pages.iter().enumerate().find_map(|(i, p)| Some((i, p.symbols.iter().position(|s| s.tag == *tag)?))).unwrap();
    let mut s = prj.pages[pi].symbols[si].clone();
    s.props.clear();
    let n = lists::entries(&prj, &a1, properties::def(&prj, "user.io").unwrap()).unwrap().len();
    let parts = ["address".to_string(), "description".to_string()];
    assert_eq!(props::place_list(&prj, pi, &mut s, "user.io", &parts, 5.0), Ok(2 * n));
    let at = |s: &openecraft_core::model::SymbolInst, key: &str| s.props.iter().find(|p| p.key == key).unwrap().offset;
    let (a, b, c) = (at(&s, "user.io[1].address"), at(&s, "user.io[2].address"), at(&s, "user.io[1].description"));
    assert!((b.y - a.y - 5.0).abs() < 1e-3 && a.x == b.x && c.y == a.y && c.x > a.x + 4.0);
    s.props.retain(|p| p.key != "user.io[2].address");
    assert_eq!(props::place_list(&prj, pi, &mut s, "user.io", &parts, 5.0), Ok(1));
    let near = |a: openecraft_core::geom::P, b: openecraft_core::geom::P| (a.x - b.x).abs() < 1e-3 && (a.y - b.y).abs() < 1e-3;
    assert!(near(at(&s, "user.io[2].address"), b), "back in its row and column");
    // The last entry, as when a point was added: below the one before it.
    let last = format!("user.io[{n}].");
    let was = at(&s, &format!("{last}address"));
    s.props.retain(|p| !p.key.starts_with(&last));
    assert_eq!(props::place_list(&prj, pi, &mut s, "user.io", &parts, 5.0), Ok(2));
    assert!(near(at(&s, &format!("{last}address")), was));
    // A part more is a column beside the others, in their rows.
    assert_eq!(props::place_list(&prj, pi, &mut s, "user.io", &[], 5.0), Ok(n));
    let more = at(&s, "user.io[2].location");
    assert!((more.y - b.y).abs() < 1e-3 && more.x > c.x + 4.0);
    assert!(props::place_list(&prj, pi, &mut s, "user.io", &["other".to_string()], 5.0).is_err());
    assert_eq!(props::lists_at(&prj, pi, &s).len(), 1);
}

#[test]
fn a_position_is_as_short_as_a_cross_reference_on_the_page_that_shows_it() {
    let (mut prj, a1) = with_io();
    define(&mut prj, list("user.io", ObjectClass::Device, "each point in sort(device_functions[plc.address <> \"\"], plc.address)\nat: link(point.function.short_position, point)")).unwrap();
    let point = prj.pages.iter().enumerate().find_map(|(i, p)| Some((i, p.symbols.iter().find(|s| s.label == "I0.0")?.clone()))).unwrap();
    let Object::Device(tag) = &a1 else { unreachable!() };
    let (pi, s) = prj.pages.iter().enumerate().find_map(|(i, p)| Some((i, p.symbols.iter().find(|s| s.tag == *tag)?.clone()))).unwrap();
    let full = get(&prj, &Object::Function(point.1.id), "function.position");
    // Without a page it is the whole designation.
    assert_eq!(get(&prj, &a1, "user.io[1].at"), full);
    let placed = PlacedProp { key: "user.io[1].at".into(), ..Default::default() };
    for from in [pi, point.0] {
        let expected = properties::position_from(&prj, point.0, point.1.pos, from);
        assert_eq!(props::text(&prj, from, &s, &placed), expected);
        // In the graphics of the symbol too, where the list is that of the device, with its link.
        let shown = props::symbol_property_shown(&prj, from, &s, "user.io[1].at");
        assert_eq!((shown.text.as_str(), shown.parts.is_some_and(|r| !r.is_empty())), (expected.as_str(), true));
    }
    let own = props::text(&prj, point.0, &s, &placed);
    assert!(own.starts_with('/') && full.ends_with(&own), "{own} of {full}");
    assert_eq!(get(&prj, &a1, "user.io[1].at"), full, "the page is forgotten afterwards");
}
