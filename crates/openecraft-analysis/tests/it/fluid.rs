use openecraft_analysis::checks;
use openecraft_core::fluid::*;
use openecraft_core::geom::{p, P};
use openecraft_core::index::Index;
use openecraft_core::issue::Severity;
use openecraft_core::model::*;
use openecraft_core::netlist::Netlist;
use openecraft_core::model::{DeviceData, SymbolInst, Wire};

fn sym(id: u64, key: &str, pos: P, tag: &str) -> SymbolInst {
    let def = openecraft_core::symbols::builtin(key).unwrap();
    SymbolInst { id, sym: key.into(), pos, tag: tag.into(), pins: def.pins.iter().map(|x| x.label.to_string()).collect(), ..Default::default() }
}

fn wire(id: u64, a: P, b: P) -> Wire {
    Wire { id, a, b, ..Default::default() }
}

/// Air supply → 5/2 valve → double-acting cylinder, and a coil with a 24 V supply.
fn pneumatics() -> Project {
    let mut prj = Project { next_id: 100, ..Default::default() };
    let pg = &mut prj.pages[0];
    pg.symbols.push(sym(1, "fl_valve52", p(100.0, 100.0), "-QM1"));
    pg.symbols.push(sym(2, "fl_source", p(104.0, 120.0), "-GQ1"));
    pg.symbols.push(sym(3, "fl_cylinder", p(104.0, 60.0), "-MM1"));
    pg.symbols.push(sym(4, "coil", p(200.0, 100.0), "-MB1"));
    pg.symbols.push(SymbolInst { label: "+24V".into(), ..sym(5, "pot_24", p(200.0, 40.0), "") });
    // Supply to port 1, port 4 to cylinder port 1, port 2 to cylinder port 2.
    pg.wires.push(wire(10, p(104.0, 108.0), p(104.0, 124.0)));
    pg.wires.push(wire(11, p(104.0, 92.0), p(104.0, 64.0)));
    pg.wires.push(wire(12, p(108.0, 92.0), p(108.0, 80.0)));
    pg.wires.push(wire(13, p(108.0, 80.0), p(120.0, 80.0)));
    pg.wires.push(wire(14, p(120.0, 80.0), p(120.0, 64.0)));
    pg.wires.push(wire(15, p(200.0, 44.0), p(200.0, 96.0)));
    prj
}

fn messages(prj: &Project) -> Vec<(Severity, String)> {
    let nl = Netlist::build(prj, false);
    problems(prj, &nl).into_iter().map(|(s, m, _)| (s, m)).collect()
}

#[test]
fn open_exhausts_vent_to_the_atmosphere() {
    let mut prj = pneumatics();
    let check = |prj: &Project| {
        let nl = Netlist::build(prj, true);
        checks::check(prj, &Index::build(prj), &nl).into_iter().map(|i| i.message()).collect::<Vec<_>>()
    };
    let msgs = messages(&prj);
    assert_eq!(msgs.iter().filter(|(s, m)| *s == Severity::Info && m.contains("open to the atmosphere")).count(), 2, "{msgs:?}");
    assert!(!check(&prj).iter().any(|m| m.contains("-QM1:3")));
    // Hydraulics: an open tank port is an open connection point.
    prj.fluid.medium = Medium::HydraulicOil;
    assert!(!messages(&prj).iter().any(|(_, m)| m.contains("open to the atmosphere")));
    assert!(check(&prj).iter().any(|m| m.contains("-QM1:3")));
}

fn wire_mut(prj: &mut Project, id: u64) -> &mut Wire {
    prj.pages[0].wires.iter_mut().find(|w| w.id == id).unwrap()
}

/// The pneumatics with the valve in valve terminal -KH1 (its coil -MB1 linked to it)
/// in +A, the air supply in +B bayed to the right of it, the cylinder in the field.
fn pneumatics_in_line_up() -> Project {
    use openecraft_core::panel::{bay_right_of, new_enclosure, place_device_on, Face};
    let mut prj = pneumatics();
    openecraft_core::parts::ensure_in_project(&mut prj, &openecraft_core::parts::PartsDb::default(), "GEN.VLV-52-24DC");
    let part = openecraft_core::parts::PartRef { number: "GEN.VLV-52-24DC".into(), count: 1, total:false, ..Default::default() };
    prj.devices.insert("-QM1".into(), DeviceData { parts: vec![part], ..Default::default() });
    prj.fluid.groups.push(openecraft_core::electrofluid::DeviceGroup { tag: "-KH1".into(), members: vec!["-QM1".into()], ..Default::default() });
    prj.fluid.links.insert("-QM1".into(), vec!["-MB1".into()]);
    for name in ["+A", "+B"] {
        let e = new_enclosure(&mut prj, "", name);
        prj.layout.enclosures.push(e);
    }
    bay_right_of(&mut prj, 1, 0);
    place_device_on(&mut prj, 1, "-GQ1", p(100.0, 300.0), Face::Plate);
    prj
}

#[test]
fn hoses_run_between_bayed_enclosures_and_in_3d() {
    let mut prj = pneumatics_in_line_up();
    openecraft_core::panel::place_device(&mut prj, 0, "-KH1", p(200.0, 300.0)).unwrap();
    let nl = Netlist::build(&prj, false);
    let supply = |hs: &[Hose]| hs.iter().find(|h| h.from.starts_with("-GQ1") || h.to.starts_with("-GQ1")).cloned().unwrap();
    // No cable passage yet: the supply hose has no route.
    assert!(supply(&hoses(&prj, &nl)).routed.is_none());
    openecraft_core::panel::add_passage(&mut prj, 0, 300.0, 80.0, 60.0);
    let r = supply(&hoses(&prj, &nl)).routed.expect("through the passage");
    assert_eq!(r.enclosure, "+A / +B");
    assert!(r.length > 0.3 && r.bends >= 2, "{r:?}");
    // The 3D routing takes the hoses too: through the passage, and to the cylinder in
    // the field through the bottom; the hose's own bend radius counts.
    wire_mut(&mut prj, 10).hose = Some(HoseConfig { bend_radius: 40.0, ..Default::default() });
    wire_mut(&mut prj, 10).length = 0.1;
    let an = openecraft_analysis::checked_analysis(&prj);
    let tubes: Vec<&openecraft_core::routing3d::RoutedItem> = an.routing.items.iter().filter(|i| i.kind == openecraft_core::routing3d::RouteKind::Tube).collect();
    assert_eq!(tubes.len(), 3);
    assert!(tubes.iter().all(|t| t.routed() && t.class == openecraft_core::routing3d::Class::Fluid), "{tubes:?}");
    let across = tubes.iter().find(|t| t.enclosures.len() == 2).expect("supply hose across");
    assert!(across.ends.iter().any(|e| e.tag == "-GQ1"));
    assert!(tubes.iter().filter(|t| t.ends.iter().any(|e| e.tag == "-MM1")).all(|t| t.ends[1].item.is_none() || t.ends[0].item.is_none()));
    assert!(an.issues.iter().any(|i| i.message().contains("shorter than its 3D route")), "set length 0.1 m");
    // The tubing list and the hose reports know the route.
    let tubing = &an.report(&prj, openecraft_core::model::ReportKind::TubingList).unwrap();
    assert!(!tubing.rows.is_empty());
}
