use super::*;
use crate::geom::p;
use crate::model::plc_hw::{BusPort, BusSystem};
use crate::netlist::{connections, Netlist};

/// Female plug symbols of the ports `(device, designation)` side by side, each a bus port of its kind.
fn with_ports(ports: &[(&str, &str, BusKind)]) -> Project {
    let mut prj = Project::default();
    for (i, (tag, port, kind)) in ports.iter().enumerate() {
        let id = 100 + i as u64;
        prj.pages[0].symbols.push(SymbolInst { id, sym: "plug_f".into(), tag: (*tag).into(), label: (*port).into(), pos: p(20.0 * i as f32, 40.0), ..Default::default() });
        let name = port.split(':').next().unwrap();
        if prj.plc.port_of(tag, name).is_none() {
            prj.plc.ports.push(BusPort { id: 200 + i as u64, device: (*tag).into(), name: name.into(), kind: *kind, ..Default::default() });
        }
    }
    prj
}

/// A line between the symbols `a` and `b`, above the others by `level`.
fn draw(prj: &mut Project, a: usize, b: usize, level: f32) {
    let pin = |prj: &Project, sym| PinRef { page: 0, sym, pin: 0 }.world(prj).unwrap();
    let (from, to) = (pin(prj, a), pin(prj, b));
    let y = from.y - 4.0 * level;
    let path = [from, p(from.x, y), p(to.x, y), to];
    for w in path.windows(2) {
        let id = 300 + prj.pages[0].wires.len() as u64;
        prj.pages[0].wires.push(Wire { id, a: w[0], b: w[1], ..Default::default() });
    }
}

fn wiring(prj: &Project) -> Vec<Connection> {
    connections(prj, &Netlist::build(prj, true), &Netlist::build(prj, false))
}

fn links(prj: &Project) -> Vec<DrawnLink> {
    drawn_links(prj, &wiring(prj))
}

#[test]
fn a_designation_names_a_port_or_one_of_its_pins() {
    assert!(names_port("X1", "X1") && names_port("X1:3", "X1"));
    assert!(!names_port("X10", "X1") && !names_port("X1", "") && !names_port("X1", "X1:3"));
}

#[test]
fn a_line_between_two_ports_becomes_their_bus_connection_once() {
    let mut prj = with_ports(&[("-T1", "X1:1", BusKind::Profinet), ("-T2", "X1:1", BusKind::Profinet), ("-T1", "X1:2", BusKind::Profinet), ("-T2", "X1:2", BusKind::Profinet), ("-T3", "X1", BusKind::Profinet)]);
    assert!(links(&prj).is_empty() && problems(&prj, &wiring(&prj)).is_empty());
    draw(&mut prj, 0, 1, 1.0);
    draw(&mut prj, 2, 3, 2.0);
    let drawn = links(&prj);
    assert_eq!(drawn.len(), 1, "two cores, one connection: {drawn:?}");
    assert_eq!(problems(&prj, &wiring(&prj)).len(), 1);
    let (made, refused) = connect_drawn(&mut prj, &drawn).unwrap();
    assert_eq!((made.len(), refused.len(), prj.plc.connections.len()), (1, 0, 1));
    assert!(problems(&prj, &wiring(&prj)).is_empty());
    let before = prj.plc.connections.clone();
    assert!(connect_drawn(&mut prj, &drawn).unwrap().0.is_empty(), "nothing left to enter");
    assert_eq!(prj.plc.connections, before);
}

#[test]
fn a_line_between_ports_of_different_bus_systems_is_refused() {
    let mut prj = with_ports(&[("-T1", "X1", BusKind::Profinet), ("-T2", "X1", BusKind::EtherCat), ("-T3", "X1", BusKind::Profinet), ("-T4", "X1", BusKind::Profinet)]);
    draw(&mut prj, 0, 1, 1.0);
    draw(&mut prj, 2, 3, 1.0);
    prj.plc.networks = vec![BusSystem { id: 1, name: "PN1".into(), ..Default::default() }, BusSystem { id: 2, name: "PN2".into(), ..Default::default() }];
    (prj.plc.ports[2].bus, prj.plc.ports[3].bus) = (1, 2);
    let drawn = links(&prj);
    let (made, refused) = connect_drawn(&mut prj, &drawn).unwrap();
    assert_eq!((made.len(), refused.len()), (0, 2));
    assert!(prj.plc.connections.is_empty());
    assert!(refused.iter().any(|i| i.message().contains("PN2")) && refused.iter().any(|i| i.message().contains("EtherCAT")));
    assert_eq!(problems(&prj, &wiring(&prj)), refused);
}

#[test]
fn a_full_port_gives_up_what_is_not_drawn_and_keeps_what_is() {
    let kind = BusKind::Profinet;
    let mut prj = with_ports(&[("-T1", "X1", kind), ("-T2", "X1", kind), ("-T3", "X1", kind), ("-T4", "X1", kind)]);
    let port = |prj: &Project, i: usize| PortRef::of_device(prj.plc.ports[i].id);
    let (a, b, c, d) = (port(&prj, 0), port(&prj, 1), port(&prj, 2), port(&prj, 3));
    prj.plc.connect(a.clone(), c.clone(), "").unwrap();
    draw(&mut prj, 0, 1, 1.0);
    let drawn = links(&prj);
    connect_drawn(&mut prj, &drawn).unwrap();
    assert_eq!(prj.plc.connections.len(), 1, "the connection that is not drawn made room");
    assert!(prj.plc.connections.iter().any(|x| same_ends(x, &drawn[0])));
    // More lines than the port takes: the one entered stays.
    let extra = DrawnLink { a, b: d, cable_tag: String::new(), at: drawn[0].at };
    let (made, refused) = connect_drawn(&mut prj, &[extra, drawn[0].clone()]).unwrap();
    assert_eq!((made.len(), refused.len(), prj.plc.connections.len()), (0, 1, 1));
    assert!([&prj.plc.connections[0].a, &prj.plc.connections[0].b].contains(&&b));
    // The two cables of a line on a port of a line bus.
    for p in &mut prj.plc.ports {
        p.kind = BusKind::ProfibusDp;
    }
    let both = [drawn[0].clone(), DrawnLink { a: b, b: c, cable_tag: String::new(), at: drawn[0].at }];
    assert_eq!(connect_drawn(&mut prj, &both).unwrap().1.len(), 0);
    assert_eq!(prj.plc.connections.len(), 2);
}

#[test]
fn the_connection_takes_the_cable_its_line_is_a_core_of() {
    let mut prj = with_ports(&[("-T1", "X1", BusKind::Profinet), ("-T2", "X1", BusKind::Profinet)]);
    draw(&mut prj, 0, 1, 1.0);
    let mut drawn = links(&prj);
    connect_drawn(&mut prj, &drawn).unwrap();
    let tag = crate::ops::add_cable(&mut prj, "");
    drawn[0].cable_tag = tag.to_string();
    let (made, _) = connect_drawn(&mut prj, &drawn).unwrap();
    assert_eq!((made.len(), prj.plc.connections.len()), (1, 1));
    assert!(prj.plc.connections[0].cable == tag);
    drawn[0].cable_tag.clear();
    assert!(connect_drawn(&mut prj, &drawn).unwrap().0.is_empty(), "a line without cable leaves the one entered by hand");
}
