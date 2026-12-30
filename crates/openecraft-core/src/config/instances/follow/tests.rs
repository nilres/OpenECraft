use super::super::tests::{generated, given, library, order, page, paths, set, station};
use super::*;
use crate::geom::p;
use crate::macro_class::instances::{create, pin, set_values, Given};
use crate::macros::MacroLibrary;
use crate::model::{SymbolInst, TextItem, Wire};
use crate::netlist::Netlist;
use crate::wirenum;
use openecraft_base::timing::limit;
use serde_json::{from_value, json};
use std::time::{Duration, Instant};

/// The library of the station whose feeder is a contactor and a motor with their parts, a line between them and a
/// terminal; star-delta has another motor part and a second contactor, and no terminal.
fn drives() -> MacroLibrary {
    let mut lib = library();
    let pin = |sym: &str, n: usize, at| Project::default().symbol(sym).unwrap().pin_world(n, at, 0, false);
    let (top, low) = (p(40.0, 20.0), p(40.0, 120.0));
    let drawn = |motor: &str, more: serde_json::Value| {
        let mut symbols = vec![json!({"id": 1, "sym": "lamp", "tag": "-M1", "pos": low, "pins": ["1", "2"]}), json!({"id": 5, "sym": "fuse", "tag": "-K1", "pos": top, "pins": ["1", "2"]})];
        symbols.push(more);
        json!({
            "symbols": symbols,
            "wires": [{"id": 2, "a": pin("fuse", 1, top), "b": pin("lamp", 0, low)}],
            "texts": [{"id": 3, "text": "{number}", "size": 2.5}],
            "devices": {"-M1": {"parts": [{"number": motor}], "description": "Motor"}}
        })
    };
    let feeder = &mut lib.macros[2];
    feeder.clip = from_value(drawn("M4", json!({"id": 6, "sym": "term", "tag": "-X1", "label": "1", "pos": p(120.0, 40.0)}))).unwrap();
    feeder.variants[0].clip = from_value(drawn("M7", json!({"id": 7, "sym": "fuse", "tag": "-K2", "pos": p(200.0, 20.0), "pins": ["1", "2"]}))).unwrap();
    lib
}

/// A project with a page drawn by hand and the stations North and South generated from [`drives`].
fn two_stations() -> (Project, u64, u64) {
    let mut prj = Project::new_default();
    prj.pages[0].texts.push(TextItem { id: 900_001, text: "Mine".into(), size: 2.5, ..Default::default() });
    let mut make = |name: &str, function: &str| {
        let id = create(&mut prj, &drives(), name, "Pump station").unwrap();
        set_values(&mut prj, id, &Given::new(), &given(&[("function", function)])).unwrap();
        assert!(generate(&mut prj, id).unwrap().errors.is_empty());
        id
    };
    let (north, south) = (make("North", "PU1"), make("South", "PU2"));
    (prj, north, south)
}

fn index(prj: &Project, id: u64, path: &str) -> usize {
    prj.pages.iter().position(|p| p.component_of(id) == Some(path)).unwrap()
}

fn symbol<'a>(prj: &'a mut Project, at: usize, name: &str) -> &'a mut SymbolInst {
    prj.pages[at].symbols.iter_mut().find(|s| s.tag.ends_with(name)).unwrap()
}

/// Runs the configuration, which must leave exactly the page `path` as it is, with a reason that has `text`, and
/// changes the others.
#[track_caller]
fn stays(prj: &mut Project, id: u64, path: &str, text: &str) -> Run {
    let was = prj.clone();
    let run = generate(prj, id).unwrap();
    let list: Vec<(&str, &str)> = run.conflicts.iter().map(|(m, e)| (m.path.as_str(), e.as_str())).collect();
    assert!(list.len() == 1 && list[0].0 == path && list[0].1.contains(text), "{list:?}");
    let old = &was.pages[index(&was, id, path)];
    assert!(prj.pages[index(prj, id, path)] == *old, "the page is as it was");
    for tag in old.symbols.iter().map(|s| &s.tag) {
        assert_eq!(prj.devices.get(tag), was.devices.get(tag), "{tag}");
    }
    // The next run lists it again and changes nothing.
    let before = prj.clone();
    let again = generate(prj, id).unwrap();
    assert_eq!(again, Run { conflicts: run.conflicts.clone(), errors: run.errors.clone(), ..Default::default() });
    assert!(*prj == before && prj.next_id == before.next_id);
    run
}

/// Changes the rules of the station the project keeps.
fn rules<T>(prj: &mut Project, change: impl FnOnce(&mut Macro) -> T) {
    let kept = prj.component_classes.iter_mut().find(|m| m.name == "Pump station").unwrap();
    let mut m = Macro::clone(kept);
    change(&mut m);
    *kept = m.into();
}

fn number_wires(prj: &mut Project) -> usize {
    let (open, nl) = (Netlist::build(prj, false), Netlist::build(prj, true));
    wirenum::renumber(prj, &open, &nl, false)
}

#[test]
fn a_page_follows_the_standard_that_gives_its_macro_in_place() {
    let (mut prj, id) = generated();
    let mut acme = library().macros[1].clone();
    acme.page_description = "Supply of acme".into();
    acme.clip.texts[0].text = "Acme".into();
    prj.standards.libraries.entry("acme".into()).or_default().component_class.push(acme.into());
    assert_eq!(generate(&mut prj, id).unwrap(), Run::default(), "acme is not in the list");
    let was = page(&prj, "supply").clone();
    for (order, text) in [(vec!["acme".to_string()], "Acme"), (vec![], was.texts[0].text.as_str())] {
        prj.standards.order = order;
        let run = generate(&mut prj, id).unwrap();
        assert_eq!((paths(&run.changed), run.conflicts.len(), run.errors.len()), (vec!["supply"], 0, 0), "{run:?}");
        let now = page(&prj, "supply");
        assert_eq!((now.id, now.symbols[0].id, now.wires[0].id, now.texts[0].text.as_str()), (was.id, was.symbols[0].id, was.wires[0].id, text));
        assert_eq!(generate(&mut prj, id).unwrap(), Run::default());
    }
}

#[test]
fn another_power_changes_the_feeders_of_one_station_and_nothing_else() {
    let (mut prj, north, _) = two_stations();
    let at = index(&prj, north, "pump[1]");
    // A line of the user from the contactor to another page region.
    let k1 = symbol(&mut prj, at, "-K1").clone();
    let from = prj.symbol("fuse").unwrap().pin_world(0, k1.pos, k1.rot, k1.mirror);
    let own = Wire { id: prj.new_id(), a: from, b: from + p(100.0, 0.0), ..Default::default() };
    prj.pages[at].wires.push(own.clone());
    assert!(number_wires(&mut prj) > 0);
    let was = prj.clone();
    assert_eq!(generate(&mut prj, north).unwrap(), Run::default(), "numbers are no change by hand");
    assert!(prj == was);

    set(&mut prj, north, &[("power", "7.5")]);
    let configured = prj.clone();
    let run = generate(&mut prj, north).unwrap();
    assert_eq!((paths(&run.changed), run.inserted.len(), run.deleted.len(), run.conflicts.len(), run.errors.len()), (vec!["pump[1]", "pump[2]"], 0, 0, 0, 0), "{run:?}");
    for (now, old) in prj.pages.iter().zip(&was.pages) {
        assert_eq!((now.id, &now.name), (old.id, &old.name));
        if now.component_of(north).is_none_or(|path| path == "supply") {
            assert!(now == old, "{}", now.name);
            for tag in old.symbols.iter().map(|s| &s.tag) {
                assert_eq!((prj.devices.get(tag), prj.device_id(tag)), (was.devices.get(tag), was.device_id(tag)));
            }
            continue;
        }
        for name in ["-M1", "-K1"] {
            let find = |p: &Page| p.symbols.iter().find(|s| s.tag.ends_with(name)).map(|s| (s.id, s.tag.clone(), s.pos)).unwrap();
            assert_eq!(find(now), find(old));
            assert_eq!(prj.device_id(&find(now).1), was.device_id(&find(old).1));
        }
        assert!(now.symbols.iter().any(|s| s.tag.ends_with("-K2")) && !now.symbols.iter().any(|s| s.tag.ends_with("-X1")));
        assert_eq!(now.wires[0], old.wires[0], "the line of the macro");
        assert_eq!(prj.devices[&now.symbols[0].tag].parts[0].number, "M7");
    }
    assert!(prj.pages[at].wires.contains(&own));
    assert_eq!(generate(&mut prj, north).unwrap(), Run::default());
    // And back: the terminal that went comes again under its tag.
    set(&mut prj, north, &[("power", "4")]);
    assert_eq!(generate(&mut prj, north).unwrap().changed.len(), 2);
    let tags = |prj: &Project| prj.pages.iter().flat_map(|p| p.symbols.iter().map(|s| s.tag.clone())).collect::<BTreeSet<_>>();
    assert_eq!(tags(&prj), tags(&configured));
}

#[test]
fn one_pump_less_and_one_more_gives_the_same_tags() {
    for located in [true, false] {
        let mut lib = drives();
        if !located {
            // Numbered tags in the structure of the station.
            lib.macros[0].components[1].structure.clear();
        }
        let mut prj = Project::new_default();
        // A project that never gives a number again gives none again here either.
        prj.device_tags.reuse = crate::model::allocation::Reuse::FillGaps;
        let id = create(&mut prj, &lib, "North", "Pump station").unwrap();
        set(&mut prj, id, &[("pumps", "3")]);
        generate(&mut prj, id).unwrap();
        let was = prj.clone();
        let tags = |prj: &Project, path: &str| page(prj, path).symbols.iter().map(|s| s.tag.clone()).collect::<Vec<_>>();
        set(&mut prj, id, &[("pumps", "2")]);
        let run = generate(&mut prj, id).unwrap();
        assert_eq!((paths(&run.deleted), run.changed.len(), run.kept_devices.len()), (vec!["pump[3]"], 0, 0));
        assert_eq!((prj.pages.len(), prj.pages[0..prj.pages.len()] == was.pages[0..prj.pages.len()]), (was.pages.len() - 1, true));
        // Without a location the terminals of all pumps are one strip.
        let gone = tags(&was, "pump[3]").into_iter().filter(|t| prj.pages.iter().all(|p| p.symbols.iter().all(|s| s.tag != *t))).collect::<Vec<_>>();
        assert_eq!(gone.len(), if located { 3 } else { 2 });
        for tag in gone {
            assert!(!prj.devices.contains_key(&tag) && prj.device_id(&tag).is_none(), "{tag} is gone from the lists");
        }
        assert!(prj.devices.contains_key(&tags(&was, "pump[2]")[0]));
        // The next step: what the first one gave is no longer marked.
        prj.numbering.given.clear();
        set(&mut prj, id, &[("pumps", "3")]);
        assert_eq!(paths(&generate(&mut prj, id).unwrap().inserted), ["pump[3]"]);
        assert_eq!(tags(&prj, "pump[3]"), tags(&was, "pump[3]"), "located: {located}");
        assert_eq!(prj.pages.iter().map(|p| &p.name).collect::<Vec<_>>(), was.pages.iter().map(|p| &p.name).collect::<Vec<_>>());
    }
}

#[test]
fn numbering_and_a_file_are_no_change_by_hand() {
    let (mut prj, north, _) = two_stations();
    number_wires(&mut prj);
    let strips: BTreeSet<String> = prj.pages.iter().flat_map(|p| &p.symbols).filter(|s| s.sym == "term").map(|s| s.tag.clone()).collect();
    for strip in &strips {
        crate::strips::renumber(&mut prj, strip);
    }
    crate::numbering::renumber_devices(&mut prj, &Default::default());
    let mut prj = Project::from_json(&prj.to_json()).unwrap();
    let unchanged = |prj: &Project| prj.pages.iter().filter(|p| p.generated).all(|p| !by_hand::is_changed(prj, p) && by_hand::rows(prj, p).iter().all(|r| !r.by_hand) && !by_hand::has_own(prj, p));
    assert!(unchanged(&prj));
    set(&mut prj, north, &[("power", "7.5"), ("pumps", "1")]);
    let run = generate(&mut prj, north).unwrap();
    assert_eq!((run.changed.len(), run.deleted.len(), run.conflicts.len()), (1, 1, 0), "{run:?}");
    let mut read = Project::from_json(&prj.to_json()).unwrap();
    assert!(unchanged(&read));
    assert_eq!(generate(&mut read, north).unwrap(), Run::default());
}

/// A change of a page (its index) by hand, with its name.
type Change = (&'static str, fn(&mut Project, usize));

#[test]
fn a_page_changed_by_hand_stays_whole() {
    let (base, north, _) = two_stations();
    let at = index(&base, north, "pump[1]");
    let changes: [Change; 10] = [
        ("a text", |prj, at| prj.pages[at].texts[0].text = "By hand".into()),
        ("the description", |prj, at| prj.pages[at].description = "Mine".into()),
        ("a symbol moved", |prj, at| prj.pages[at].symbols[1].pos.x += 5.0),
        ("another symbol", |prj, at| prj.pages[at].symbols[1].sym = "lamp".into()),
        ("a designation", |prj, at| prj.pages[at].symbols[0].pins[0] = "U".into()),
        ("a line deleted", |prj, at| prj.pages[at].wires.clear()),
        ("a symbol deleted", |prj, at| {
            prj.pages[at].symbols.remove(1);
        }),
        ("a wire number", |prj, at| {
            let line = prj.pages[at].wires[0].clone();
            let id = prj.new_id();
            prj.pages[at].conn_defs.push(crate::model::ConnDef { id, pos: line.at_share(0.5), line: line.id, t: 0.5, number: "77".into(), fixed: true, hidden: true, ..Default::default() });
        }),
        ("a wire colour", |prj, at| {
            let line = prj.pages[at].wires[0].clone();
            let id = prj.new_id();
            prj.pages[at].conn_defs.push(crate::model::ConnDef { id, pos: line.at_share(0.5), line: line.id, t: 0.5, color: "RD".into(), hidden: true, ..Default::default() });
        }),
        ("a property", |prj, at| {
            let id = prj.pages[at].symbols[0].id;
            crate::properties::put(prj, &crate::properties::Object::Function(id), "function.text", "Mine");
        }),
    ];
    for (what, change) in changes {
        let mut prj = base.clone();
        change(&mut prj, at);
        assert!(by_hand::is_changed(&prj, &prj.pages[at]), "{what}");
        // Nothing to do: nothing to say.
        assert_eq!(generate(&mut prj, north).unwrap(), Run::default(), "{what}");
        let (mut less, mut structure) = (prj.clone(), prj.clone());
        set(&mut prj, north, &[("power", "7.5")]);
        assert_eq!(paths(&stays(&mut prj, north, "pump[1]", "by hand").changed), ["pump[2]"], "{what}");
        // Neither is it moved nor deleted.
        pin(&mut less, north, "pump[1]", Some(Pin::Off)).unwrap();
        stays(&mut less, north, "pump[1]", "by hand");
        rules(&mut structure, |m| m.components[1].structure.insert("location".into(), "if(index = 1, \"Q1\", \"P2\")".into()));
        stays(&mut structure, north, "pump[1]", "by hand");
    }
}

#[test]
fn what_the_user_drew_stays_on_a_page_that_follows_and_keeps_one_that_would_go() {
    let (base, north, _) = two_stations();
    let at = index(&base, north, "pump[2]");
    let mut prj = base.clone();
    let id = prj.new_id();
    let note = TextItem { id, text: "Note".into(), size: 2.5, pos: p(300.0, 200.0), ..Default::default() };
    prj.pages[at].texts.push(note.clone());
    set(&mut prj, north, &[("power", "7.5")]);
    assert_eq!(generate(&mut prj, north).unwrap().changed.len(), 2);
    assert!(prj.pages[at].texts.contains(&note));
    set(&mut prj, north, &[("pumps", "1")]);
    stays(&mut prj, north, "pump[2]", "not generated");
    // A comment of a review and a property of the page too.
    let mut comment = base.clone();
    comment.review.comments.push(crate::model::review::Comment { id: 77, page: base.pages[at].id, text: "?".into(), ..Default::default() });
    let mut property = base.clone();
    property.pages[at].values = from_value(json!({"page.remark": "Mine"})).unwrap();
    for mut prj in [comment, property] {
        set(&mut prj, north, &[("pumps", "1")]);
        stays(&mut prj, north, "pump[2]", "not generated");
    }
}

#[test]
fn structure_identifiers_the_user_changed_stay_and_the_others_follow() {
    let (mut prj, north, _) = two_stations();
    let at = index(&prj, north, "pump[1]");
    let mut dt = Dt::of_page(&prj.pages[at]);
    dt.location = "CAB".into();
    ops::set_page_structure(&mut prj, at, &dt, true);
    let ids: Vec<_> = prj.pages[at].symbols.iter().map(|s| (s.id, prj.device_id(&s.tag))).collect();
    set_values(&mut prj, north, &Given::new(), &given(&[("function", "PU9")])).unwrap();
    let run = generate(&mut prj, north).unwrap();
    assert_eq!((paths(&run.changed), run.conflicts.len()), (vec!["supply", "pump[1]", "pump[2]"], 0), "{run:?}");
    let (first, second) = (&prj.pages[at], &prj.pages[index(&prj, north, "pump[2]")]);
    assert_eq!((first.function.as_str(), first.location.as_str(), second.function.as_str(), second.location.as_str()), ("PU9", "CAB", "PU9", "P2"));
    assert_eq!(first.symbols[0].tag, "=PU9+CAB-M1", "the devices move along");
    assert_eq!(prj.devices["=PU9+CAB-M1"].parts[0].number, "M4");
    assert_eq!(first.symbols.iter().map(|s| (s.id, prj.device_id(&s.tag))).collect::<Vec<_>>(), ids);
    assert_eq!(generate(&mut prj, north).unwrap(), Run::default());
}

#[test]
fn pages_can_take_the_structure_of_each_other_one_after_another() {
    let (mut prj, id) = generated();
    set(&mut prj, id, &[("pumps", "3")]);
    generate(&mut prj, id).unwrap();
    let put = |prj: &mut Project, rule: &str| rules(prj, |m| m.components[1].structure.insert("location".into(), rule.into()));
    // P1 to P2, P2 to P3, P3 to P4.
    put(&mut prj, "join(\"\", \"P\", index + 1)");
    let run = generate(&mut prj, id).unwrap();
    assert_eq!((paths(&run.changed), run.conflicts.len()), (vec!["pump[1]", "pump[2]", "pump[3]"], 0), "{run:?}");
    assert_eq!((page(&prj, "pump[1]").symbols[0].tag.as_str(), page(&prj, "pump[3]").symbols[0].tag.as_str()), ("=PU1+P2-M1", "=PU1+P4-M1"));
    // A tag of the user is in the way of one page.
    put(&mut prj, "join(\"\", \"P\", index + 4)");
    prj.pages[0].symbols.push(SymbolInst { id: 900_002, sym: "no_contact".into(), tag: "=PU1+P5-M1".into(), ..Default::default() });
    stays(&mut prj, id, "pump[1]", "=PU1+P5-M1");
}

#[test]
fn a_wire_at_a_connection_point_that_would_go_keeps_the_page() {
    let (mut prj, north, _) = two_stations();
    set(&mut prj, north, &[("power", "7.5")]);
    generate(&mut prj, north).unwrap();
    let at = index(&prj, north, "pump[1]");
    let k2 = symbol(&mut prj, at, "-K2").clone();
    let from = prj.symbol("fuse").unwrap().pin_world(1, k2.pos, k2.rot, k2.mirror);
    let far = SymbolInst { id: prj.new_id(), sym: "lamp".into(), tag: "-P9".into(), pos: from + p(0.0, 60.0), pins: vec!["1".into(), "2".into()], ..Default::default() };
    let to = prj.symbol("lamp").unwrap().pin_world(0, far.pos, 0, false);
    prj.pages[at].symbols.push(far);
    let id = prj.new_id();
    prj.pages[at].wires.push(Wire { id, a: from, b: to, ..Default::default() });
    prj.sync_device_ids();
    set(&mut prj, north, &[("power", "4")]);
    assert_eq!(paths(&stays(&mut prj, north, "pump[1]", &format!("{}:2", k2.tag)).changed), ["pump[2]"]);
}

#[test]
fn released_and_held_pages_stay() {
    let (base, north, _) = two_stations();
    let at = index(&base, north, "pump[1]");
    for (power, pumps) in [("7.5", "2"), ("4", "0")] {
        let mut prj = base.clone();
        prj.pages[at].locked = true;
        set(&mut prj, north, &[("power", power), ("pumps", pumps)]);
        let run = stays(&mut prj, north, "pump[1]", "");
        assert_eq!(run.changed.len() + run.deleted.len(), 1);
        // Held by another user.
        let mut prj = base.clone();
        set(&mut prj, north, &[("power", power), ("pumps", pumps)]);
        let run = generate_except(&mut prj, north, &[base.pages[at].id].into()).unwrap();
        assert_eq!((run.conflicts.len(), run.conflicts[0].0.path.as_str(), run.changed.len() + run.deleted.len()), (1, "pump[1]", 1));
        assert!(prj.pages[index(&prj, north, "pump[1]")] == base.pages[at]);
    }
    // A device of the page has a function on a released or held one, which the new tag would change.
    let mut prj = base.clone();
    let tag = symbol(&mut prj, at, "-K1").tag.clone();
    prj.pages[0].symbols.push(SymbolInst { id: 900_003, sym: "no_contact".into(), tag, ..Default::default() });
    set_values(&mut prj, north, &Given::new(), &given(&[("function", "PU9")])).unwrap();
    let mut held = prj.clone();
    let run = generate_except(&mut held, north, &[prj.pages[0].id].into()).unwrap();
    assert_eq!(run.conflicts.iter().map(|(m, _)| m.path.as_str()).collect::<Vec<_>>(), ["pump[1]"]);
    assert!(held.pages[0] == prj.pages[0]);
    prj.pages[0].locked = true;
    let released = prj.pages[0].clone();
    stays(&mut prj, north, "pump[1]", "");
    assert!(prj.pages[0] == released);
}

#[test]
fn a_page_a_project_option_switches_off_is_found_and_stays() {
    let (mut prj, north, _) = two_stations();
    let members = [prj.pages[index(&prj, north, "pump[1]")].id].into();
    prj.model_options.options.push(crate::options::ModelOption { name: "One".into(), active: false, members, ..Default::default() });
    crate::options::settle(&mut prj);
    let off = |prj: &Project| prj.whole_pages().find(|p| p.component_of(north) == Some("pump[1]")).cloned();
    let was = off(&prj);
    for values in [[("power", "7.5"), ("pumps", "2")], [("power", "4"), ("pumps", "0")]] {
        let mut prj = prj.clone();
        set(&mut prj, north, &values);
        let run = generate(&mut prj, north).unwrap();
        assert_eq!((run.conflicts.len(), run.conflicts[0].0.path.as_str(), run.inserted.len(), run.changed.len() + run.deleted.len()), (1, "pump[1]", 0, 1));
        assert!(off(&prj) == was);
    }
}

#[test]
fn data_changed_by_hand_is_not_overwritten_nor_deleted() {
    let (base, north, _) = two_stations();
    let at = index(&base, north, "pump[1]");
    let motor = base.pages[at].symbols[0].tag.clone();
    // Another motor part: star-delta would write one too.
    let mut prj = base.clone();
    prj.devices.get_mut(&motor).unwrap().parts[0].number = "MINE".into();
    prj.sync_device_ids();
    set(&mut prj, north, &[("power", "7.5")]);
    let mut less = prj.clone();
    assert_eq!(paths(&stays(&mut prj, north, "pump[1]", &motor).changed), ["pump[2]"]);
    // The page that goes leaves the device to the lists.
    pin(&mut less, north, "pump[1]", Some(Pin::Off)).unwrap();
    let run = generate(&mut less, north).unwrap();
    assert_eq!((paths(&run.deleted), &run.kept_devices), (vec!["pump[1]"], &vec![motor.clone()]));
    assert_eq!(less.devices[&motor].parts[0].number, "MINE");
    // Data of a device that the change does not touch stays as it is and is remembered as changed by hand.
    let mut prj = base.clone();
    let k1 = symbol(&mut prj, at, "-K1").tag.clone();
    prj.devices.entry(k1.clone()).or_default().description = "Mine".into();
    prj.sync_device_ids();
    set(&mut prj, north, &[("power", "7.5")]);
    assert_eq!(generate(&mut prj, north).unwrap().changed.len(), 2);
    assert_eq!(prj.devices[&k1].description, "Mine");
    let row = |prj: &Project| by_hand::rows(prj, &prj.pages[at]).into_iter().find(|r| r.tag == k1).unwrap().by_hand;
    assert!(row(&prj) && row(&Project::from_json(&prj.to_json()).unwrap()));
    // Also a value of a device that has no row of its own.
    let mut prj = base.clone();
    assert!(!prj.devices.contains_key(&k1));
    crate::properties::define(&mut prj, crate::model::properties::PropDef { key: "user.note".into(), name: "Note".into(), ..Default::default() }).unwrap();
    crate::properties::set(&mut prj, &crate::properties::Object::Device(k1.clone()), "user.note", "Mine").unwrap();
    assert!(!prj.devices.contains_key(&k1));
    pin(&mut prj, north, "pump[1]", Some(Pin::Off)).unwrap();
    assert_eq!(generate(&mut prj, north).unwrap().kept_devices, std::slice::from_ref(&k1));
    let id = prj.device_id(&k1).expect("the device is there");
    assert_eq!(crate::properties::row_texts(&prj, id), [("user.note".to_string(), "Mine".to_string())]);
}

/// A plug the user defined exists without a placed pin: it does not go with the pages that show its pins.
#[test]
fn a_plug_the_user_defined_stays_when_its_pages_go() {
    use crate::plugs::{add_pins, define, definition, Definition};
    use crate::symbols::PinKind;
    let mut lib = drives();
    lib.macros[0].components[1].structure.clear();
    lib.macros[2].clip.symbols[2].sym = "plug_pair".into();
    // Before the first run, and after it.
    for before in [true, false] {
        let mut prj = Project::new_default();
        let mine = |prj: &mut Project| define(prj, "-X1", Definition { text: Some("Mine".into()), ..Default::default() }).unwrap();
        if before {
            mine(&mut prj);
            // The first page shows the pin that waits for its symbol; without one it would bring a plug of its own.
            add_pins(&mut prj, "-X1", &["1".into()], Some(PinKind::Pair)).unwrap();
        }
        let id = create(&mut prj, &lib, "North", "Pump station").unwrap();
        generate(&mut prj, id).unwrap();
        assert!(prj.pages.iter().any(|p| p.symbols.iter().any(|s| s.tag == "-X1")), "{before}");
        let mut none = prj.clone();
        if !before {
            mine(&mut prj);
        }
        set(&mut prj, id, &[("pumps", "0")]);
        let run = generate(&mut prj, id).unwrap();
        assert_eq!((run.deleted.len(), &run.kept_devices), (2, &vec!["-X1".to_string()]), "{before}");
        assert_eq!(definition(&prj, "-X1").unwrap().text, "Mine");
        if !before {
            // One that is only drawn goes.
            set(&mut none, id, &[("pumps", "0")]);
            assert!(generate(&mut none, id).unwrap().kept_devices.is_empty() && !none.plugs.contains_key("-X1"));
        }
    }
}

#[test]
fn a_device_that_is_used_elsewhere_stays_when_its_page_goes() {
    let (mut prj, north, _) = two_stations();
    let at = index(&prj, north, "pump[2]");
    let motor = prj.pages[at].symbols[0].tag.clone();
    prj.pages[0].symbols.push(SymbolInst { id: 900_004, sym: "no_contact".into(), tag: motor.clone(), ..Default::default() });
    let row = prj.devices[&motor].clone();
    set(&mut prj, north, &[("pumps", "1")]);
    let run = generate(&mut prj, north).unwrap();
    assert_eq!((run.deleted.len(), run.kept_devices.len()), (1, 0));
    assert_eq!(prj.devices[&motor], row);
}

#[test]
fn a_cable_of_the_drawing_goes_with_its_page_only() {
    let mut lib = drives();
    let clip = &mut lib.macros[2].clip;
    clip.wires[0].cable = "-W1".into();
    clip.wires[0].core = "1".into();
    clip.cables = vec![from_value(json!({"tag": "-W1", "cores": "1 2 3"})).unwrap()];
    let mut prj = Project::new_default();
    let id = create(&mut prj, &lib, "North", "Pump station").unwrap();
    generate(&mut prj, id).unwrap();
    let tags = |prj: &Project| prj.cables.iter().map(|c| c.tag.clone()).collect::<Vec<_>>();
    let was = tags(&prj);
    assert_eq!(was.len(), 2);
    let mut by_hand = prj.clone();
    set(&mut prj, id, &[("pumps", "1")]);
    let all = prj.clone();
    let run = generate(&mut prj, id).unwrap();
    assert_eq!((run.deleted.len(), run.kept_devices.len(), tags(&prj)), (1, 0, vec![was[0].clone()]));
    // With the configuration both go, with their devices.
    let mut without = all.clone();
    super::super::delete(&mut without, id, Some(super::super::Pages::Delete)).unwrap();
    assert!(without.cables.is_empty() && without.devices.keys().all(|t| !t.ends_with("-M1")), "{:?}", tags(&without));
    by_hand.cables[1].cores = "1 2 3 4 5".into();
    set(&mut by_hand, id, &[("pumps", "1")]);
    let run = generate(&mut by_hand, id).unwrap();
    assert_eq!((&run.kept_devices, tags(&by_hand)), (&vec![was[1].clone()], was.clone()));

    // A core marked as spare is a change by hand.
    let mut spare = all.clone();
    spare.cables[1].core_row_mut("3", || 900_010).unwrap().spare = true;
    let run = generate(&mut spare, id).unwrap();
    assert_eq!((&run.kept_devices, tags(&spare)), (&vec![was[1].clone()], was.clone()));
    // So is the colour or the cross-section of one.
    let mut colour = all.clone();
    colour.cables[1].core_row_mut("2", || 900_010).unwrap().color = "BK".into();
    let run = generate(&mut colour, id).unwrap();
    assert_eq!((&run.kept_devices, tags(&colour)), (&vec![was[1].clone()], was.clone()));
    // One that is a line of a harness is in use there.
    let mut line = all.clone();
    let lines = vec![line.cables[1].id];
    line.harnesses.push(crate::model::harness::Harness { id: 900_020, tag: "-WH1".into(), lines, ..Default::default() });
    let run = generate(&mut line, id).unwrap();
    assert_eq!((run.deleted.len(), run.kept_devices.len(), tags(&line)), (1, 0, was.clone()));
    // One given to a connection of a page that stays is in use there.
    let ends: Vec<u64> = (900_011..900_013).collect();
    let mut carries = all.clone();
    for id in &ends {
        carries.pages[0].symbols.push(SymbolInst { id: *id, sym: "no_contact".into(), ..Default::default() });
    }
    carries.cables[1].core_row_mut("2", || 900_010).unwrap().connection = Some(crate::model::connection::ConnectionKey::new((ends[0], 0), (ends[1], 0)));
    let run = generate(&mut carries, id).unwrap();
    assert_eq!((run.deleted.len(), run.kept_devices.len(), tags(&carries)), (1, 0, was));
    // So it is when the page would change to a drawing without the cable.
    let (mut prj, free) = (all.clone(), all);
    set(&mut prj, id, &[("pumps", "2"), ("power", "7.5")]);
    let mut without = prj.clone();
    prj.pages[0].symbols.extend(carries.pages[0].symbols.iter().filter(|s| ends.contains(&s.id)).cloned());
    prj.cables[1].core_row_mut("2", || 900_010).unwrap().connection = Some(crate::model::connection::ConnectionKey::new((ends[0], 0), (ends[1], 0)));
    stays(&mut prj, id, "pump[2]", &free.cables[1].tag);
    assert_eq!((generate(&mut without, id).unwrap().changed.len(), without.cables.len()), (2, 0));
}

#[test]
fn two_pages_of_one_device_follow_together() {
    // The feeder and the heater have functions of the same motor.
    let mut lib = drives();
    let shared = "=PU1+ALL-M1";
    for m in &mut lib.macros[2..] {
        for clip in std::iter::once(&mut m.clip).chain(m.variants.iter_mut().map(|v| &mut v.clip)) {
            clip.symbols[0].tag = shared.into();
        }
    }
    let mut prj = Project::new_default();
    let id = create(&mut prj, &lib, "North", "Pump station").unwrap();
    set(&mut prj, id, &[("pumps", "1"), ("heater", "true")]);
    generate(&mut prj, id).unwrap();
    set(&mut prj, id, &[("power", "7.5")]);
    let run = generate(&mut prj, id).unwrap();
    assert_eq!((paths(&run.changed), run.conflicts.len()), (vec!["pump[1]"], 0), "{run:?}");
    for p in prj.pages.iter().filter(|p| p.generated) {
        assert!(by_hand::rows(&prj, p).iter().all(|r| !r.by_hand), "{}", p.name);
    }
}

#[test]
fn a_component_that_fails_keeps_its_page_and_a_macro_without_its_former_drawing_changes() {
    let (mut prj, id) = generated();
    let put = |prj: &mut Project, rule: &str| rules(prj, |m| m.components[1].values.insert("variant".into(), rule.into()));
    // A variant the macro does not have.
    put(&mut prj, "if(index = 1, \"GONE\", \"SD\")");
    let first = page(&prj, "pump[1]").clone();
    let run = generate(&mut prj, id).unwrap();
    assert_eq!((paths(&run.changed), run.errors.len(), run.errors[0].0.as_str()), (vec!["pump[2]"], 1, "pump[1]"));
    assert!(*page(&prj, "pump[1]") == first);
    // The macro is gone.
    prj.component_classes.retain(|m| m.name != "Heater");
    set(&mut prj, id, &[("heater", "true")]);
    let was = prj.clone();
    assert!(generate(&mut prj, id).map_or(true, |run| !run.wrote()));
    assert!(prj == was);
}

#[test]
fn the_last_page_leaves_an_empty_one() {
    let (mut prj, id) = generated();
    prj.pages.remove(0);
    pin(&mut prj, id, "supply", Some(Pin::Off)).unwrap();
    set(&mut prj, id, &[("pumps", "0")]);
    assert_eq!(generate(&mut prj, id).unwrap().deleted.len(), 3);
    assert!(prj.pages.len() == 1 && prj.pages[0].is_empty() && !prj.pages[0].generated);
    assert_eq!(order(&prj), ["-"]);
    assert_eq!(generate(&mut prj, id).unwrap(), Run::default());
}

#[test]
fn a_page_generated_twice_loses_the_second_one() {
    let (mut prj, id) = generated();
    let mut twin = page(&prj, "supply").clone();
    twin.id = prj.new_id();
    prj.pages.push(twin.clone());
    let run = generate(&mut prj, id).unwrap();
    assert_eq!((run.deleted.len(), run.deleted[0].id, order(&prj)), (1, twin.id, vec!["-", "supply", "pump[1]", "pump[2]"]));
}

#[test]
fn one_value_of_a_configuration_with_200_pages_changes_only_the_pages_it_has_to() {
    let mut lib = drives();
    // Star-delta for one pump only.
    lib.macros[0].parameters.push(from_value(json!({"name": "big", "kind": "number", "default": "0"})).unwrap());
    lib.macros[0].components[1].values.insert("variant".into(), "if(power > 5.5, \"SD\", if(index = big, \"SD\", \"DOL\"))".into());
    let mut prj = Project::new_default();
    let id = create(&mut prj, &lib, "North", "Pump station").unwrap();
    set(&mut prj, id, &[("pumps", "199")]);
    generate(&mut prj, id).unwrap();
    for (values, changed) in [([("power", "4"), ("big", "7")], 1), ([("power", "7.5"), ("big", "7")], 198)] {
        let was = prj.clone();
        set(&mut prj, id, &values);
        let start = Instant::now();
        let run = generate(&mut prj, id).unwrap();
        let took = start.elapsed();
        assert_eq!((run.changed.len(), run.inserted.len(), run.deleted.len(), run.conflicts.len()), (changed, 0, 0, 0));
        assert_eq!(prj.pages.iter().zip(&was.pages).filter(|(now, old)| now != old).count(), changed);
        // One page at once; all of them take their time in the change of each macro, more on a busy computer.
        assert!(took <= limit(Duration::from_millis(if changed == 1 { 500 } else { 30_000 })), "{changed}: {took:?}");
    }
}

#[test]
fn the_station_of_another_name_is_not_touched() {
    let (mut prj, id) = generated();
    let south = station(&mut prj, "South", "PU2");
    generate(&mut prj, south).unwrap();
    let was = prj.clone();
    set(&mut prj, id, &[("pumps", "0")]);
    generate(&mut prj, id).unwrap();
    let of = |prj: &Project| prj.pages.iter().filter(|p| p.component_of(south).is_some()).cloned().collect::<Vec<_>>();
    assert!(of(&prj) == of(&was) && of(&prj).len() == 3);
}

#[test]
fn data_that_was_there_before_is_the_users() {
    let mut lib = drives();
    lib.macros[0].components[1].structure.clear();
    let strip = "-X1";
    let mine = |prj: &mut Project| {
        prj.devices.entry(strip.into()).or_default().description = "Mine".into();
        prj.sync_device_ids();
    };
    let make = |before: bool| {
        let mut prj = Project::new_default();
        if before {
            mine(&mut prj);
        }
        let id = create(&mut prj, &lib, "North", "Pump station").unwrap();
        generate(&mut prj, id).unwrap();
        (prj, id)
    };
    // Before the first run: the pages join the strip.
    let (prj, id) = make(true);
    assert!(prj.pages.iter().any(|p| p.symbols.iter().any(|s| s.tag == strip)));
    let mut none = prj.clone();
    set(&mut none, id, &[("pumps", "0")]);
    let run = generate(&mut none, id).unwrap();
    assert_eq!((run.deleted.len(), &run.kept_devices, none.devices[strip].description.as_str()), (2, &vec![strip.to_string()], "Mine"));
    let mut deleted = prj.clone();
    super::super::delete(&mut deleted, id, Some(super::super::Pages::Delete)).unwrap();
    assert_eq!(deleted.devices[strip].description, "Mine");
    // Between two runs: the page that comes does not take it for generated.
    let (mut prj, id) = make(false);
    mine(&mut prj);
    set(&mut prj, id, &[("pumps", "3")]);
    assert_eq!(generate(&mut prj, id).unwrap().inserted.len(), 1);
    // Star-delta has no terminal: the last one would take the strip along.
    let mut star = prj.clone();
    set(&mut star, id, &[("power", "7.5")]);
    let run = generate(&mut star, id).unwrap();
    assert!(!run.conflicts.is_empty() && star.devices[strip].description == "Mine", "{run:?}");
    set(&mut prj, id, &[("pumps", "0")]);
    let run = generate(&mut prj, id).unwrap();
    assert_eq!((run.deleted.len(), &run.kept_devices, prj.devices[strip].description.as_str()), (3, &vec![strip.to_string()], "Mine"));
}

#[test]
fn a_device_that_a_cable_that_stays_names_stays_too() {
    let mut lib = drives();
    let clip = &mut lib.macros[2].clip;
    clip.wires[0].cable = "-W1".into();
    clip.wires[0].core = "1".into();
    clip.cables = vec![from_value(json!({"tag": "-W1", "cores": "1 2 3"})).unwrap()];
    let mut prj = Project::new_default();
    let id = create(&mut prj, &lib, "North", "Pump station").unwrap();
    generate(&mut prj, id).unwrap();
    let at = index(&prj, id, "pump[2]");
    let motor = symbol(&mut prj, at, "-M1").tag.clone();
    let cable = prj.pages[at].wires[0].cable.clone();
    let row = prj.cables.iter_mut().find(|c| c.tag == cable).unwrap();
    row.values.insert("cable.source".into(), motor.clone());
    set(&mut prj, id, &[("pumps", "1")]);
    let run = generate(&mut prj, id).unwrap();
    assert_eq!((run.deleted.len(), &run.kept_devices), (1, &vec![cable.clone()]));
    assert!(prj.devices.contains_key(&motor) && prj.cable(&cable).is_some());
}

#[test]
fn a_newer_macro_keeps_ids_tags_numbers_and_wires() {
    let (mut prj, north, _) = two_stations();
    let at = index(&prj, north, "pump[1]");
    let k1 = symbol(&mut prj, at, "-K1").clone();
    let from = prj.symbol("fuse").unwrap().pin_world(0, k1.pos, k1.rot, k1.mirror);
    let own = Wire { id: prj.new_id(), a: from, b: from + p(100.0, 0.0), ..Default::default() };
    prj.pages[at].wires.push(own.clone());
    number_wires(&mut prj);
    // The terminal has another number since.
    symbol(&mut prj, at, "-X1").label = "7".into();
    assert!(!by_hand::is_changed(&prj, &prj.pages[at]));
    let was = prj.pages[at].clone();
    let mut lib = drives();
    lib.macros[2].clip.texts[0].text = "New {number}".into();
    macro_boxes::update_macro(&mut prj, &lib, Some("Pump feeder"));
    let run = generate(&mut prj, north).unwrap();
    assert_eq!((paths(&run.changed), run.conflicts.len()), (vec!["pump[1]", "pump[2]"], 0), "{run:?}");
    let now = &prj.pages[at];
    let symbols = |p: &Page| p.symbols.iter().map(|s| (s.id, s.tag.clone(), s.label.clone(), s.pos)).collect::<Vec<_>>();
    assert_eq!(symbols(now), symbols(&was));
    assert_eq!(now.texts[0].text, "New 1");
    assert!(now.wires.contains(&own) && now.wires.len() == was.wires.len());
    let number = |prj: &Project, p: &Page| wirenum::number_of(prj, &wirenum::unit_of_wire(prj, &Netlist::build(prj, false), p.wires[0].id).unwrap());
    assert!(!number(&prj, now).is_empty());
}
