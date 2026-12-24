use super::*;
use crate::geom::{p, P};
use crate::model::connection::PinKey;
use crate::model::{Cable, ConnDef, SymbolInst, Wire};

fn coil(prj: &mut Project, x: f32, tag: &str) {
    let def = crate::symbols::builtin("coil").unwrap();
    let id = prj.new_id();
    prj.pages[0].symbols.push(SymbolInst { id, sym: "coil".into(), pos: p(x, 70.0), tag: tag.into(), pins: def.pins.iter().map(|x| x.label.to_string()).collect(), ..Default::default() });
}

fn wire(prj: &mut Project, a: P, b: P, core: &str) {
    let id = prj.new_id();
    prj.pages[0].wires.push(Wire { id, a, b, cable: "-W1".into(), core: core.into(), ..Default::default() });
}

/// -K1 and -K2 joined at A1 by core 1 and at A2 by core 2 of -W1 (cores 1 2 3).
fn project() -> Project {
    let mut prj = Project::default();
    coil(&mut prj, 60.0, "-K1");
    coil(&mut prj, 140.0, "-K2");
    wire(&mut prj, p(60.0, 66.0), p(140.0, 66.0), "1");
    wire(&mut prj, p(60.0, 74.0), p(140.0, 74.0), "2");
    let id = prj.new_id();
    prj.cables.push(Cable { id, tag: "-W1".into(), cores: "1 2 3".into(), ..Default::default() });
    prj
}

type Carried = Vec<(String, ConnectionKey)>;

/// The core of each connection as the wires give it, and as the rows give it.
fn both(prj: &Project) -> (Carried, Carried) {
    let (nl, open) = (Netlist::build(prj, true), Netlist::build(prj, false));
    let mut wires: Vec<_> = crate::netlist::connections(prj, &nl, &open).into_iter().filter(|c| !c.core.is_empty()).map(|c| (c.core, c.key)).collect();
    let mut rows: Vec<_> = prj.cables[0].core_rows.iter().filter_map(|r| r.connection.map(|k| (r.name.clone(), k))).collect();
    wires.sort();
    rows.sort();
    (wires, rows)
}

#[test]
fn the_rows_take_the_connections_of_the_wires_once() {
    let mut prj = project();
    assert!(migrate(&mut prj));
    let (wires, rows) = both(&prj);
    assert_eq!(wires.len(), 2);
    assert_eq!(wires, rows);
    assert!(!migrate(&mut prj));
    assert!(!sync(&mut prj));
    // Saved and read again, the rows are the same and need no migration.
    let mut back = Project::from_json(&prj.to_json()).unwrap();
    assert_eq!(back.cables, prj.cables);
    assert!(!migrate(&mut back));
}

#[test]
fn the_rows_follow_an_edit_of_the_wires() {
    let mut prj = project();
    sync(&mut prj);
    // The cores exchanged: each row takes the other connection.
    let before = prj.clone();
    prj.pages[0].wires[0].core = "2".into();
    prj.pages[0].wires[1].core = "1".into();
    follow(&mut prj, &before, None);
    let (wires, rows) = both(&prj);
    assert_eq!(wires, rows);
    assert_eq!(prj.cables[0].core_rows.len(), 2);
    // A core no wire names any more is freed; its row stays.
    let before = prj.clone();
    prj.pages[0].wires[1].cable.clear();
    prj.pages[0].wires[1].core.clear();
    let page = prj.pages[0].id;
    follow(&mut prj, &before, Some(&[page]));
    assert_eq!(prj.cables[0].core_row("1").and_then(|r| r.connection), None);
    let (wires, rows) = both(&prj);
    assert_eq!(wires, rows);
}

#[test]
fn a_core_assigned_without_wires_is_kept() {
    let mut prj = project();
    let key = ConnectionKey::new((1, 0), (2, 0));
    prj.cables[0].core_row_mut("3", || 99).unwrap().connection = Some(key);
    sync(&mut prj);
    assert_eq!(prj.cables[0].core_row("3").and_then(|r| r.connection), Some(key));
    // An edit beside the wires leaves the rows alone.
    let before = prj.clone();
    prj.pages[0].symbols[0].tag = "-K3".into();
    follow(&mut prj, &before, None);
    assert_eq!(prj.cables, before.cables);
}

#[test]
fn a_core_the_cable_lacks_gets_no_row() {
    let mut prj = project();
    prj.pages[0].wires[1].core = "7".into();
    sync(&mut prj);
    assert_eq!(prj.cables[0].core_rows.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["1"]);
}

/// Plan 2.29, PR 3: the cable and core of a connection are those of the row that carries it, a wire's when no row does.
#[test]
fn the_connections_read_the_core_of_the_row_that_carries_them() {
    let mut prj = project();
    prj.pages[0].wires[1].cable.clear();
    prj.pages[0].wires[1].core.clear();
    sync(&mut prj);
    let (nl, open) = (Netlist::build(&prj, true), Netlist::build(&prj, false));
    let drawn = crate::netlist::connections_of(&prj, &nl, &open, |_| true);
    let free = drawn.iter().find(|c| c.core.is_empty()).unwrap().key;
    prj.cables[0].core_row_mut("3", || 99).unwrap().connection = Some(free);
    let cores = |prj: &Project| -> Vec<(String, String)> {
        let mut v: Vec<_> = crate::netlist::connections(prj, &nl, &open).into_iter().map(|c| (c.cable, c.core)).collect();
        v.sort();
        v
    };
    assert_eq!(cores(&prj), [("-W1".to_string(), "1".to_string()), ("-W1".into(), "3".into())]);
    // A row of a designation the cable lacks is not read.
    prj.cables[0].cores = "1 2".into();
    assert_eq!(cores(&prj), [(String::new(), String::new()), ("-W1".into(), "1".into())]);
}

#[test]
fn a_reconnected_core_is_read_from_its_wire() {
    let read = |prj: &Project| {
        let (nl, open) = (Netlist::build(prj, true), Netlist::build(prj, false));
        (crate::netlist::connections(prj, &nl, &open), crate::netlist::connections_of(prj, &nl, &open, |_| true))
    };
    // The two wires change places, both with a core, then the second without one: the edit names
    // no other core, so the rows stay as they were.
    for cores in [2, 1] {
        let mut prj = project();
        if cores == 1 {
            prj.pages[0].wires[1].cable.clear();
            prj.pages[0].wires[1].core.clear();
        }
        sync(&mut prj);
        let before = prj.clone();
        let (first, second) = (prj.pages[0].wires[0].clone(), prj.pages[0].wires[1].clone());
        (prj.pages[0].wires[0].a, prj.pages[0].wires[0].b) = (second.a, second.b);
        (prj.pages[0].wires[1].a, prj.pages[0].wires[1].b) = (first.a, first.b);
        follow(&mut prj, &before, None);
        assert_eq!(prj.cables, before.cables);
        let (connections, wires) = read(&prj);
        assert_eq!(connections, wires);
        assert_eq!(connections.iter().filter(|c| !c.core.is_empty()).count(), cores);
    }
}

#[test]
fn the_rows_follow_the_core_of_a_pre_planned_point() {
    let mut prj = project();
    prj.pages[0].wires.pop();
    let (a, b) = (prj.pages[0].symbols[0].id, prj.pages[0].symbols[1].id);
    let id = prj.new_id();
    let point = ConnDef { id, from: Some(PinKey(a, 1)), to: Some(PinKey(b, 1)), cable: "-W1".into(), core: "2".into(), ..Default::default() };
    prj.pages[0].conn_defs.push(point);
    sync(&mut prj);
    let key = ConnectionKey::new((a, 1), (b, 1));
    assert_eq!(prj.cables[0].core_row("2").and_then(|r| r.connection), Some(key));
    let before = prj.clone();
    prj.pages[0].conn_defs[0].core = "3".into();
    follow(&mut prj, &before, None);
    assert_eq!(prj.cables[0].core_row("2").and_then(|r| r.connection), None);
    assert_eq!(prj.cables[0].core_row("3").and_then(|r| r.connection), Some(key));
}

/// -W1 with core 1 on the first wire, the second wire without cable, its connection on core 3 by
/// its row only.
fn carried_by_a_row_only() -> Project {
    let mut prj = project();
    prj.pages[0].wires[1].cable.clear();
    prj.pages[0].wires[1].core.clear();
    sync(&mut prj);
    let (nl, open) = (Netlist::build(&prj, true), Netlist::build(&prj, false));
    let free = crate::netlist::connections_of(&prj, &nl, &open, |_| true).into_iter().find(|c| c.core.is_empty()).unwrap().key;
    prj.cables[0].core_row_mut("3", || 99).unwrap().connection = Some(free);
    prj
}

/// Plan 2.29, PR 3b: a wire reads the cable and core of the row that carries its connection; the
/// net of a wire without cable is among the cored ones through the row.
#[test]
fn a_wire_reads_the_core_of_the_row_that_carries_its_connection() {
    let prj = carried_by_a_row_only();
    let (nl, open) = (Netlist::build(&prj, true), Netlist::build(&prj, false));
    let cored = crate::netlist::cored(&prj, &nl, &open);
    assert_eq!(cored, crate::netlist::connections(&prj, &nl, &open));
    let cores = crate::netlist::wire_cores(&cored);
    let [first, second] = [0, 1].map(|i| (0, prj.pages[0].wires[i].id));
    assert_eq!(cores.get(&first), Some(&("-W1", "1")));
    assert_eq!(cores.get(&second), Some(&("-W1", "3")));
    assert_eq!(crate::netlist::wire_cores_on_page(&cored, 0), cores);
    assert!(crate::netlist::wire_cores_on_page(&cored, 1).is_empty());
    // Without the row the second wire is no cable's and its net not a cored one.
    let mut free = prj.clone();
    free.cables[0].core_rows.retain(|r| r.name != "3");
    let cored = crate::netlist::cored(&free, &nl, &open);
    assert_eq!(cored.len(), 1);
    assert_eq!(crate::netlist::wire_cores(&cored).get(&second), None);
}

/// Plan 2.29, PR 3b: the connections of a net without traced routes share its wires; where they
/// run on different cores a wire is left out and keeps its own fields.
#[test]
fn a_wire_of_connections_on_different_cores_is_left_out() {
    let mut prj = carried_by_a_row_only();
    coil(&mut prj, 220.0, "-K3");
    wire(&mut prj, p(140.0, 74.0), p(220.0, 74.0), "");
    prj.pages[0].wires[2].cable.clear();
    let (nl, open) = (Netlist::build(&prj, true), Netlist::build(&prj, false));
    let cored = crate::netlist::cored(&prj, &nl, &open);
    let second = (0, prj.pages[0].wires[1].id);
    let held: Vec<_> = cored.iter().filter(|c| c.wires.contains(&second)).map(|c| (c.cable.as_str(), c.core.as_str(), c.route_traced)).collect();
    assert_eq!(held.len(), 2, "{held:?}");
    assert_eq!(crate::netlist::wire_cores(&cored).get(&second), None);
}

/// Plan 2.29, PR 3b: the net a pre-planned point is drawn by is among the cored ones, so the point
/// is no connection of its own there.
#[test]
fn a_drawn_pre_planned_point_is_no_cored_connection_of_its_own() {
    let mut prj = project();
    prj.pages[0].wires[1].cable.clear();
    prj.pages[0].wires[1].core.clear();
    let (a, b) = (prj.pages[0].symbols[0].id, prj.pages[0].symbols[1].id);
    let id = prj.new_id();
    prj.pages[0].conn_defs.push(ConnDef { id, from: Some(PinKey(a, 1)), to: Some(PinKey(b, 1)), ..Default::default() });
    let (nl, open) = (Netlist::build(&prj, true), Netlist::build(&prj, false));
    let all = crate::netlist::connections(&prj, &nl, &open);
    let cored = crate::netlist::cored(&prj, &nl, &open);
    assert_eq!(cored.len(), 2);
    assert!(cored.iter().all(|c| all.contains(c)));
}

/// Plan 2.29, PR 3b-2: below the funnel a pair a row carries is a core of its own, with the colour
/// its core names (`potentials::core_props`), where its wires name no cable; a colour set on the
/// wire stays.
#[test]
fn a_pair_a_row_carries_takes_the_colour_its_core_names_without_wire_fields() {
    let mut prj = project();
    prj.cables[0].cores = "BN BU".into();
    for w in &mut prj.pages[0].wires {
        w.cable.clear();
        w.core.clear();
    }
    let (nl, open) = (Netlist::build(&prj, true), Netlist::build(&prj, false));
    let keys: Vec<ConnectionKey> = crate::netlist::connections_of(&prj, &nl, &open, |_| true).iter().map(|c| c.key).collect();
    assert_eq!(keys.len(), 2);
    prj.cables[0].core_row_mut("BN", || 98).unwrap().connection = Some(keys[0]);
    let read = |prj: &Project| -> Vec<(String, String, String)> {
        let mut v: Vec<_> = crate::netlist::connections(prj, &nl, &open).into_iter().filter(|c| c.key == keys[0]).map(|c| (c.cable, c.core, c.color)).collect();
        v.sort();
        v
    };
    assert_eq!(read(&prj), [("-W1".to_string(), "BN".to_string(), "BN".to_string())]);
    // The wires' reading (the load migration's) has no core.
    assert!(crate::netlist::connections_of(&prj, &nl, &open, |_| true).iter().all(|c| c.cable.is_empty()));
    for w in &mut prj.pages[0].wires {
        w.color = "OG".into();
    }
    assert_eq!(read(&prj), [("-W1".to_string(), "BN".to_string(), "OG".to_string())]);
}

/// The row of a core a wire names for another connection (a wire reconnected) is out of date: the
/// pair it still carries reads neither the core nor its colour.
#[test]
fn a_row_out_of_date_gives_no_colour_below_the_funnel() {
    let mut prj = project();
    prj.cables[0].cores = "BN BU".into();
    let w = &mut prj.pages[0].wires;
    (w[0].cable, w[0].core) = Default::default();
    w[1].core = "BN".into();
    let (nl, open) = (Netlist::build(&prj, true), Netlist::build(&prj, false));
    let plain = crate::netlist::connections_of(&prj, &nl, &open, |_| true).into_iter().find(|c| c.cable.is_empty()).unwrap();
    prj.cables[0].core_row_mut("BN", || 98).unwrap().connection = Some(plain.key);
    let read = crate::netlist::connections(&prj, &nl, &open).into_iter().find(|c| c.key == plain.key).unwrap();
    assert_eq!((read.cable, read.core, read.color), (String::new(), String::new(), plain.color));
}
