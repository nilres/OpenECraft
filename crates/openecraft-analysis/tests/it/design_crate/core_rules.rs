use openecraft_core::core_rules::{alongside, apply, apply_new, draw, free_cores, insert, one, plan, plan_new, put, Misfit, Place};
use openecraft_core::cabledef;
use openecraft_core::geom::p;
use openecraft_core::model::*;
use openecraft_core::netlist::{connections, Connection, Netlist};
use openecraft_core::testkit::Kit;

const CABLE: &str = "-W1";

/// Terminals above a motor wired to U1, V1, W1 and PE, the wires on the cable -W1 whose rows put
/// them on `on` of the cores `cores`, in that order.
fn motor(cores: &str, cross_section: &str, on: [&str; 4]) -> Project {
    let mut k = Kit::new();
    let m = k.sym("motor3", 60.0, 150.0, "-M1", "");
    let def = k.prj.symbol("motor3").unwrap();
    k.cable(CABLE, cores, cross_section, 5.0);
    let mut wires = Vec::new();
    for (i, pin) in def.pins.iter().enumerate() {
        let x = def.pin_world(i, p(60.0, 150.0), 0, false).x;
        let t = k.sym("term", x, 60.0, "-X1", &(i + 1).to_string());
        let point = k.prj.pages[0].symbols.iter().find(|s| s.id == t).unwrap().pins[1].clone();
        wires.push((pin.label.to_string(), k.wire((t, &point), (m, pin.label))));
    }
    let mut prj = k.prj;
    let conns = drawn(&prj);
    for (label, core) in ["U1", "V1", "W1", "PE"].iter().zip(on) {
        let wire = wires.iter().find(|w| w.0 == *label).unwrap().1;
        let key = conns.iter().find(|c| c.wires.iter().any(|w| w.1 == wire)).unwrap().key;
        prj.pages[0].wires.iter_mut().find(|w| w.id == wire).unwrap().set_cable(CABLE);
        if !core.is_empty() {
            let id = prj.new_id();
            prj.cables[0].core_row_mut(core, || id).unwrap().connection = Some(key);
        }
    }
    prj
}

fn drawn(prj: &Project) -> Vec<Connection> {
    connections(prj, &Netlist::build(prj, true), &Netlist::build(prj, false))
}

/// The core of each point of the motor, as the connections read it.
fn cores(prj: &Project) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = drawn(prj).iter().filter(|c| c.cable == CABLE).map(|c| {
        let at = if prj.pages[0].symbols[c.a.sym].tag == "-M1" { c.a } else { c.b };
        (prj.pages[0].symbols[at.sym].pins[at.pin].clone(), c.core.clone())
    }).collect();
    v.sort();
    v
}

fn run(prj: &mut Project, keep: bool) -> Vec<Place> {
    let plan = plan(prj, &drawn(prj), CABLE, keep);
    apply(prj, CABLE, &plan);
    plan
}

fn pairs(list: [(&str, &str); 4]) -> Vec<(String, String)> {
    list.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
}

fn wire(prj: &mut Project, x: usize) -> &mut Wire {
    &mut prj.pages[0].wires[x]
}

#[test]
fn a_protective_conductor_goes_to_the_protective_core_and_the_rest_stays() {
    let mut prj = motor("1 2 3 GNYE", "1.5 mm²", ["GNYE", "2", "3", "1"]);
    let done = run(&mut prj, true);
    assert_eq!(cores(&prj), pairs([("PE", "GNYE"), ("U1", "1"), ("V1", "2"), ("W1", "3")]));
    assert_eq!((done.iter().filter(|p| p.moves()).count(), done.iter().filter(|p| p.misfit.is_some()).count()), (2, 0));
    let before = prj.clone();
    assert!(run(&mut prj, true).iter().all(|p| !p.moves()) && prj == before, "a second run finds nothing");
}

/// F06.6: a definition point names the pair of its connection, which goes onto a core of it; one without a pair gives way.
#[test]
fn a_connection_goes_to_a_core_of_the_pair_its_point_names() {
    let mut prj = motor("1 2 3 4 GNYE", "1.5 mm²", ["1", "2", "3", "GNYE"]);
    prj.cables[0].set_pairs(["1", "1", "2", "2"]);
    let ask = |prj: &mut Project, x: usize, pair: &str| {
        let (id, w) = (prj.new_id(), prj.pages[0].wires[x].clone());
        prj.pages[0].conn_defs.push(ConnDef { id, line: w.id, pos: w.at_share(0.5), t: 0.5, pair: pair.into(), cable: CABLE.into(), ..Default::default() });
    };
    ask(&mut prj, 0, "2");
    ask(&mut prj, 1, "2");
    let issues = |prj: &Project| openecraft_analysis::checked_analysis(prj).issues.iter().filter(|i| i.message().contains("is not of pair 2")).count();
    assert_eq!(issues(&prj), 2);
    let plan = run(&mut prj, true);
    assert!(plan.iter().all(|p| p.misfit.is_none()), "{plan:?}");
    let on = cores(&prj);
    let core = |pin: &str| on.iter().find(|c| c.0 == pin).unwrap().1.as_str();
    let mut pair = [core("U1"), core("V1")];
    pair.sort_unstable();
    assert_eq!((pair, core("PE")), (["3", "4"], "GNYE"));
    assert!(["1", "2"].contains(&core("W1")));
    assert_eq!(issues(&prj), 0);

    // A pair with no free core left, and one the cable does not have.
    ask(&mut prj, 2, "2");
    let at = |prj: &Project, plan: &[Place], x: usize| {
        let wire = prj.pages[0].wires[x].id;
        let key = drawn(prj).iter().find(|c| c.wires.iter().any(|w| w.1 == wire)).unwrap().key;
        plan.iter().find(|p| p.key == key).unwrap().clone()
    };
    let plan = run(&mut prj, true);
    assert_eq!(at(&prj, &plan, 2).misfit, Some(Misfit::NoneFree));
    prj.pages[0].conn_defs.last_mut().unwrap().pair = "7".into();
    let plan = run(&mut prj, true);
    let place = at(&prj, &plan, 2);
    assert_eq!((place.misfit, place.moves()), (Some(Misfit::Pair), false));
}

#[test]
fn a_protective_conductor_never_lands_on_another_core_nor_another_on_its() {
    // No protective core: the conductor stays where it is and is named, and none takes its core.
    let mut prj = motor("1 2 3 4 5", "1.5 mm²", ["", "2", "3", "1"]);
    let done = run(&mut prj, true);
    assert_eq!(cores(&prj), pairs([("PE", "1"), ("U1", "4"), ("V1", "2"), ("W1", "3")]));
    assert_eq!(done.iter().filter_map(|p| p.misfit).collect::<Vec<_>>(), [Misfit::Kind]);
    // Three conductors, two cores and a protective one: the third gets none.
    let mut prj = motor("1 2 GNYE", "1.5 mm²", ["1", "2", "", "GNYE"]);
    let done = run(&mut prj, false);
    assert_eq!(cores(&prj), pairs([("PE", "GNYE"), ("U1", "1"), ("V1", "2"), ("W1", "")]));
    assert_eq!(done.iter().filter_map(|p| p.misfit).collect::<Vec<_>>(), [Misfit::NoneFree]);
}

/// The done-when of F09.4: a core of 5 mm² takes a connection that states none, a core that
/// states none no connection of 5 mm².
#[test]
fn a_core_without_a_cross_section_is_no_answer_to_a_connection_that_asks_for_one() {
    let mut prj = motor("1 2 3 GNYE", "5 mm²", ["", "", "", ""]);
    assert!(run(&mut prj, true).iter().all(|p| p.misfit.is_none() && p.core.is_some()));
    let mut prj = motor("1 2 3 GNYE", "", ["1", "2", "3", "GNYE"]);
    wire(&mut prj, 0).cross_section = "5 mm²".into();
    let done = run(&mut prj, true);
    assert_eq!(done.iter().filter_map(|p| p.misfit).collect::<Vec<_>>(), [Misfit::CrossSection]);
    assert!(done.iter().all(|p| !p.moves()), "named, not moved");
    // Too thin is no better than unknown; one core of the cable that is thick enough is found.
    let id = prj.new_id();
    prj.cables[0].core_rows.iter_mut().find(|r| r.name == "1").unwrap().cross_section = "2.5 mm²".into();
    assert_eq!(run(&mut prj, true).iter().filter(|p| p.misfit.is_some()).count(), 1);
    prj.cables[0].core_row_mut("3", || id).unwrap().cross_section = "6 mm²".into();
    let done = run(&mut prj, true);
    assert!(done.iter().all(|p| p.misfit.is_none()), "{done:?}");
    assert_eq!(done.iter().filter(|p| p.moves()).count(), 2, "the one on core 3 gives way");
}

#[test]
fn the_colour_a_wire_states_finds_its_core_and_spares_stay_free() {
    let mut prj = motor("BN BK GY BU GNYE", "1.5 mm²", ["BN", "BK", "GY", "GNYE"]);
    wire(&mut prj, 0).color = "BU".into();
    let id = prj.new_id();
    prj.cables[0].core_row_mut("BU", || id).unwrap().spare = true;
    assert_eq!(run(&mut prj, true).iter().filter_map(|p| p.misfit).collect::<Vec<_>>(), [Misfit::NoneFree], "the blue core is reserved");
    prj.cables[0].core_row_mut("BU", || 0).unwrap().spare = false;
    assert!(run(&mut prj, true).iter().all(|p| p.misfit.is_none()));
    assert!(cores(&prj).iter().any(|c| c.1 == "BU"));
}

#[test]
fn all_cores_are_taken_in_the_order_of_the_drawing() {
    let mut prj = motor("1 2 3 GNYE", "1.5 mm²", ["3", "1", "2", "GNYE"]);
    assert!(run(&mut prj, true).iter().all(|p| !p.moves()), "all fit");
    run(&mut prj, false);
    assert_eq!(cores(&prj), pairs([("PE", "GNYE"), ("U1", "1"), ("V1", "2"), ("W1", "3")]));
}

/// Takes the wires of the points `points` of [`motor`] off the cable.
fn loose(prj: &mut Project, points: &[&str]) {
    for c in drawn(prj) {
        let at = if prj.pages[0].symbols[c.a.sym].tag == "-M1" { c.a } else { c.b };
        if points.contains(&prj.pages[0].symbols[at.sym].pins[at.pin].as_str()) {
            for w in c.wires.iter() {
                prj.pages[0].wires.iter_mut().find(|x| x.id == w.1).unwrap().set_cable("");
            }
            prj.cables[0].core_rows.iter_mut().filter(|r| r.connection == Some(c.key)).for_each(|r| r.connection = None);
        }
    }
}

fn collect(prj: &mut Project) -> Vec<Place> {
    let conns = drawn(prj);
    let keys = alongside(prj, &conns, CABLE);
    let plan = plan_new(prj, &conns, CABLE, &keys);
    apply_new(prj, &conns, CABLE, &plan);
    plan
}

/// F09.3: the wires beside a cable become its cores, the protective one on the protective core.
#[test]
fn connections_between_the_devices_of_a_cable_are_collected() {
    let mut prj = motor("1 2 3 GNYE", "1.5 mm²", ["3", "", "", ""]);
    loose(&mut prj, &["V1", "W1", "PE"]);
    assert_eq!(cores(&prj), [("U1".to_string(), "3".to_string())]);
    let done = collect(&mut prj);
    assert!(done.len() == 3 && done.iter().all(|p| p.moves() && p.misfit.is_none()), "{done:?}");
    assert_eq!(cores(&prj), pairs([("PE", "GNYE"), ("U1", "3"), ("V1", "1"), ("W1", "2")]));
    assert!(collect(&mut prj).is_empty(), "a second run finds none");
    assert!(prj.pages[0].wires.iter().all(|w| w.cable == CABLE), "the wires name the cable, so that it is drawn at them");
}

/// What the cable has stays, even on a core that a new connection needs or that does not suit it.
#[test]
fn collecting_moves_no_connection_the_cable_has() {
    let mut prj = motor("1 2 GNYE", "1.5 mm²", ["GNYE", "1", "", ""]);
    loose(&mut prj, &["W1", "PE"]);
    let done = collect(&mut prj);
    assert_eq!(cores(&prj), pairs([("PE", ""), ("U1", "GNYE"), ("V1", "1"), ("W1", "2")]).into_iter().filter(|c| !c.1.is_empty()).collect::<Vec<_>>());
    assert_eq!(done.iter().filter_map(|p| p.misfit).collect::<Vec<_>>(), [Misfit::NoneFree], "the protective conductor stays a single wire");
}

#[test]
fn only_connections_on_no_cable_between_the_same_devices_are_found() {
    let found = |prj: &Project| alongside(prj, &drawn(prj), CABLE).len();
    let mut prj = motor("1 2 3 GNYE", "1.5 mm²", ["1", "", "", ""]);
    assert_eq!(found(&prj), 0, "all on the cable, with a core or without");
    loose(&mut prj, &["V1", "W1", "PE"]);
    assert_eq!(found(&prj), 3);
    // Another cable, a harness and another device each take one away.
    let conns = drawn(&prj);
    let free: Vec<&Connection> = conns.iter().filter(|c| c.cable.is_empty()).collect();
    let (first, second, third) = (free[0].wires[0].1, free[1].key, free[2].key);
    prj.pages[0].wires.iter_mut().find(|w| w.id == first).unwrap().set_cable("-W2");
    assert_eq!(found(&prj), 2);
    prj.harnesses.push(harness::Harness { tag: "-WH1".into(), wires: vec![second], ..Default::default() });
    assert_eq!(found(&prj), 1);
    let at = conns.iter().find(|c| c.key == third).map(|c| if prj.pages[0].symbols[c.a.sym].tag == "-X1" { c.a } else { c.b }).unwrap();
    prj.pages[0].symbols[at.sym].tag = "-X2".into();
    assert_eq!(found(&prj), 0);
}

/// The first wire at the point `point` of the motor.
fn wire_to(prj: &Project, point: &str) -> (usize, u64) {
    let conns = drawn(prj);
    let c = conns.iter().find(|c| [c.a, c.b].iter().any(|at| prj.pages[0].symbols[at.sym].pins[at.pin] == point)).unwrap();
    c.wires[0]
}

fn place(prj: &mut Project, core: &str, point: &str, replace: bool) -> Result<(), String> {
    let one = one(prj, &drawn(prj), CABLE, core, wire_to(prj, point), replace)?;
    put(prj, CABLE, &one);
    Ok(())
}

/// F09.3: the cores of a cable go on the connections one by one, whatever their order in the drawing.
#[test]
fn cores_are_placed_one_by_one() {
    let mut prj = motor("1 2 3 GNYE", "1.5 mm²", ["", "", "", ""]);
    loose(&mut prj, &["U1", "V1", "W1", "PE"]);
    let id = prj.new_id();
    prj.cables[0].core_row_mut("3", || id).unwrap().spare = true;
    let free = |prj: &Project| free_cores(prj, &drawn(prj), CABLE);
    assert_eq!(free(&prj), ["1", "2", "GNYE"], "a spare core is not offered");
    place(&mut prj, "2", "U1", false).unwrap();
    place(&mut prj, "GNYE", "PE", false).unwrap();
    assert_eq!(cores(&prj), [("PE", "GNYE"), ("U1", "2")].map(|(a, b)| (a.to_string(), b.to_string())));
    assert_eq!(free(&prj), ["1"]);
    assert!(place(&mut prj, "2", "V1", false).unwrap_err().contains("not free"));
    assert!(place(&mut prj, "3", "V1", false).unwrap_err().contains("not free"));
}

#[test]
fn a_core_placed_by_hand_keeps_to_its_kind() {
    let mut prj = motor("1 GNYE", "1.5 mm²", ["", "", "", ""]);
    loose(&mut prj, &["U1", "V1", "W1", "PE"]);
    assert!(place(&mut prj, "1", "PE", true).unwrap_err().contains("same kind"));
    assert!(place(&mut prj, "GNYE", "U1", true).unwrap_err().contains("same kind"));
    assert!(cores(&prj).is_empty());
}

/// A connection on another core or another cable is only taken off it when asked.
#[test]
fn a_connection_leaves_its_core_only_when_replaced() {
    let mut prj = motor("1 2 3 GNYE", "1.5 mm²", ["1", "2", "", ""]);
    assert!(place(&mut prj, "3", "U1", false).unwrap_err().contains("core 1 of cable -W1"));
    place(&mut prj, "3", "U1", true).unwrap();
    assert!(free_cores(&prj, &drawn(&prj), CABLE).contains(&"1".to_string()));
    // On a cable of its own, by the text of its wires and by a core row.
    prj.cables.push(Cable { tag: "-W2".into(), cores: "7".into(), id: 9_000, ..Default::default() });
    let (_, wire) = wire_to(&prj, "V1");
    let key = drawn(&prj).iter().find(|c| c.wires.iter().any(|w| w.1 == wire)).unwrap().key;
    prj.cables[0].core_rows.iter_mut().filter(|r| r.connection == Some(key)).for_each(|r| r.connection = None);
    let id = prj.new_id();
    prj.cables[1].core_row_mut("7", || id).unwrap().connection = Some(key);
    prj.pages[0].wires.iter_mut().find(|w| w.id == wire).unwrap().set_cable("-W2");
    assert!(place(&mut prj, "2", "V1", false).unwrap_err().contains("cable -W2"));
    place(&mut prj, "2", "V1", true).unwrap();
    let c = drawn(&prj).into_iter().find(|c| c.key == key).unwrap();
    assert_eq!((c.cable.as_str(), c.core.as_str()), (CABLE, "2"));
    assert!(prj.cables[1].core_row("7").unwrap().connection.is_none());
}

/// F09.3: a cable part starts with its definition line; what it crosses gets the cores that fit, the shield and
/// the rest are left to place.
#[test]
fn a_cable_part_is_inserted_with_its_definition_line() {
    let mut prj = motor("7", "1.5 mm²", ["", "", "", ""]);
    loose(&mut prj, &["U1", "V1", "W1", "PE"]);
    let mut part = openecraft_core::parts::catalog().iter().find(|p| p.group == "Cables" && p.tech_value("Cores").is_some_and(|c| c.split(' ').count() == 5)).unwrap().clone();
    let list: Vec<String> = part.tech_value("Cores").unwrap().split(' ').map(String::from).collect();
    let conns = drawn(&prj);
    let made = insert(&mut prj, &conns, 0, [p(0.0, 100.0), p(200.0, 100.0)], &part, "");
    assert_eq!((made.places.len(), made.places.iter().filter(|p| p.moves() && p.misfit.is_none()).count()), (4, 4), "{made:?}");
    let cable = prj.cable(&made.cable).unwrap().clone();
    assert_eq!((cable.part.as_str(), cable.core_list()), (part.number.as_str(), list));
    let on = |prj: &Project, tag: &str| drawn(prj).iter().filter(|c| c.cable == tag && !c.core.is_empty()).count();
    assert_eq!((on(&prj, &made.cable), free_cores(&prj, &drawn(&prj), &made.cable).len()), (4, 1));
    let protective = drawn(&prj).iter().find(|c| c.core == "GNYE").map(|c| prj.pages[0].symbols[c.a.sym].pins[c.a.pin] == "PE" || prj.pages[0].symbols[c.b.sym].pins[c.b.pin] == "PE");
    assert_eq!(protective, Some(true));
    assert!(cabledef::problems(&prj).is_empty(), "{:?}", cabledef::problems(&prj));
    // The connections have their cable now: a second line across them takes none; a shield core draws the shield.
    part.set_tech_value("Cores", Some("1 SH"));
    let conns = drawn(&prj);
    let other = insert(&mut prj, &conns, 0, [p(0.0, 110.0), p(200.0, 110.0)], &part, "-W50");
    assert!(other.places.is_empty() && other.cable == "-W50");
    let shield = |id: u64| prj.pages[0].cable_defs.iter().find(|d| d.id == id).unwrap().shield;
    assert!(shield(other.id));
    assert_eq!(on(&prj, &made.cable), 4);
}

/// A core placed by hand under a definition line of its cable counts as assigned there.
#[test]
fn a_core_placed_under_a_definition_line_counts_for_the_line() {
    let mut prj = motor("1 2 3 GNYE", "1.5 mm²", ["", "", "", ""]);
    loose(&mut prj, &["U1", "V1", "W1", "PE"]);
    let id = prj.new_id();
    prj.pages[0].cable_defs.push(CableDef { id, a: p(0.0, 100.0), b: p(200.0, 100.0), cable: CABLE.into(), ..Default::default() });
    for (core, point) in [("1", "U1"), ("2", "V1"), ("3", "W1")] {
        place(&mut prj, core, point, false).unwrap();
    }
    assert_eq!(cabledef::problems(&prj).len(), 1, "one wire is open yet");
    place(&mut prj, "GNYE", "PE", false).unwrap();
    assert!(cabledef::problems(&prj).is_empty(), "{:?}", cabledef::problems(&prj));
}

/// The wires of [`motor`] on no cable, with the standard cable `cores`.
fn bare_motor(cores: &str) -> Project {
    let mut prj = motor("1", "", [""; 4]);
    prj.cables.clear();
    prj.pages[0].wires.iter_mut().for_each(|w| w.set_cable(""));
    let part = openecraft_core::parts::Part { number: "STD".into(), group: "Cables".into(), type_number: "T".into(), tech_data: format!("Cores: {cores}\nCross-section: 1.5 mm²"), ..Default::default() };
    prj.parts.push(part);
    prj.wire_settings.standard_cable = "STD".into();
    prj
}

fn across() -> [openecraft_core::geom::P; 2] {
    [p(0.0, 90.0), p(200.0, 90.0)]
}

/// F09.10: the protective conductor gets the protective core wherever it is, and cores left over are not taken.
#[test]
fn a_line_takes_the_fitting_cores_of_the_standard_cable() {
    let mut prj = bare_motor("GNYE BN BK GY BU");
    let id = draw(&mut prj, 0, across(), CABLE);
    assert_eq!(prj.pages[0].cable_defs.iter().find(|d| d.id == id).unwrap().cable, CABLE);
    assert_eq!(cores(&prj), pairs([("PE", "GNYE"), ("U1", "BN"), ("V1", "BK"), ("W1", "GY")]));
    let c = prj.cable(CABLE).unwrap();
    assert_eq!((c.core_list().join(" ").as_str(), c.cross_section.as_str(), c.part.as_str(), c.cable_type.as_str()), ("GNYE BN BK GY", "1.5 mm²", "", ""));
    assert!(cabledef::problems(&prj).is_empty());
}

/// The pairs of the standard cable go with the cores taken; one of which only a core is taken is none.
#[test]
fn the_cores_of_the_standard_cable_keep_their_pairs() {
    let mut prj = bare_motor("GNYE BN BK GY BU");
    prj.parts.last_mut().unwrap().tech_data += "\nCore pairs: - 1 1 2 2";
    draw(&mut prj, 0, across(), CABLE);
    let c = prj.cable(CABLE).unwrap();
    assert_eq!((c.cores.as_str(), c.core_pairs.as_str()), ("GNYE BN BK GY", "- 1 1"));
}

/// Without a protective core the protective conductor stays without a core, and the check names the line.
#[test]
fn a_connection_the_standard_cable_has_no_core_for_stays_open() {
    let mut prj = bare_motor("BN BK GY BU");
    draw(&mut prj, 0, across(), CABLE);
    assert_eq!(cores(&prj).len(), 3);
    assert_eq!(cabledef::problems(&prj).len(), 1);
}

/// A line over wires of a cable is one of that cable and gives its free cores to the others.
#[test]
fn a_line_over_a_cable_joins_it() {
    let mut prj = motor("1 2 3 GNYE", "1.5 mm²", ["1", "2", "3", "GNYE"]);
    let parts = bare_motor("BN BK GY GNYE");
    (prj.parts, prj.wire_settings) = (parts.parts.clone(), parts.wire_settings.clone());
    let x = |prj: &Project, tag: &str| prj.pages[0].wires.iter().filter(|w| w.cable == tag).map(|w| w.id).max().unwrap();
    let last = x(&prj, CABLE);
    prj.pages[0].wires.iter_mut().filter(|w| w.id == last).for_each(|w| w.set_cable(""));
    let key = drawn(&prj).iter().find(|c| c.wires.iter().any(|w| w.1 == last)).unwrap().key;
    prj.cables[0].core_rows.iter_mut().filter(|r| r.connection == Some(key)).for_each(|r| r.connection = None);
    assert_eq!(cores(&prj).len(), 3);
    draw(&mut prj, 0, across(), "");
    assert_eq!((prj.cables.len(), cores(&prj).len(), prj.pages[0].cable_defs[0].cable.as_str()), (1, 4, CABLE));
}

/// Without a standard cable, or one that is not in the project, the cores are numbered.
#[test]
fn without_a_standard_cable_the_cores_are_numbered() {
    for set in ["", "GONE"] {
        let mut prj = bare_motor("BN BK GY GNYE");
        prj.wire_settings.standard_cable = set.into();
        draw(&mut prj, 0, across(), CABLE);
        assert_eq!(prj.cable(CABLE).unwrap().cores, "1 2 3 4");
    }
}

/// Three wires from the symbols `top` down to the symbols `bottom` (kind, tag, label), left to right, no cable.
fn three(top: [(&str, &str, &str); 3], bottom: [(&str, &str, &str); 3], order: CoreOrder) -> Project {
    let mut k = Kit::new();
    for (i, (a, b)) in top.into_iter().zip(bottom).enumerate() {
        let x = 60.0 + 20.0 * i as f32;
        let ends = (k.sym(a.0, x, 60.0, a.1, a.2), k.sym(b.0, x, 150.0, b.1, b.2));
        k.wire_at((ends.0, 1), (ends.1, 0));
    }
    k.prj.wire_settings.core_order = order;
    k.prj
}

/// The cores of the connections of the only cable, left to right.
fn left_to_right(prj: &Project) -> String {
    let mut v: Vec<(i64, String)> = drawn(prj).iter().filter(|c| !c.cable.is_empty()).map(|c| (c.a.world(prj).unwrap().x as i64, c.core.clone())).collect();
    v.sort();
    v.into_iter().map(|c| c.1).collect::<Vec<_>>().join(" ")
}

fn generated(mut prj: Project, device: &str) -> Project {
    use openecraft_core::cablegen::{generate, Options, Scope};
    let conns = drawn(&prj);
    let made = generate(&mut prj, &conns, &Options { scope: Scope::Devices([device.to_string()].into()), ..Default::default() });
    assert_eq!(made.cables.len(), 1);
    prj
}

/// By the rules of a new project `-T1` is the source against `-XP1` and `-X2`.
const STRIP: [(&str, &str, &str); 3] = [("term", "-T1", "3"), ("term", "-T1", "1"), ("term", "-T1", "2")];

/// F09.10: the strip at the source or the pins of the plug at the target say which connection comes first.
#[test]
fn the_cores_follow_the_strip_or_the_pins_of_the_plug() {
    let plug = [("plug_pair", "-XP1", "2"), ("plug_pair", "-XP1", "3"), ("plug_pair", "-XP1", "1")];
    for (order, want) in [(CoreOrder::Drawing, "1 2 3"), (CoreOrder::Source, "3 1 2"), (CoreOrder::PlugPins, "2 3 1")] {
        let mut prj = generated(three(STRIP, plug, order), "-T1");
        assert_eq!(left_to_right(&prj), want, "{order:?}");
        // The same order when the cores of a cable are taken anew.
        let tag = prj.cables[0].tag.clone();
        prj.wire_settings.core_order = CoreOrder::Drawing;
        let places = plan(&prj, &drawn(&prj), &tag, false);
        apply(&mut prj, &tag, &places);
        assert_eq!(left_to_right(&prj), "1 2 3");
        prj.wire_settings.core_order = order;
        assert!(plan(&prj, &drawn(&prj), &tag, true).iter().all(|p| !p.moves()), "those with a core keep it");
        let places = plan(&prj, &drawn(&prj), &tag, false);
        apply(&mut prj, &tag, &places);
        assert_eq!(left_to_right(&prj), want, "{order:?}");
    }
}

/// Without a plug at the target its pins say nothing: the strip at the source counts.
#[test]
fn plug_pins_without_a_plug_are_the_order_of_the_source() {
    let strip = [("term", "-X2", "2"), ("term", "-X2", "3"), ("term", "-X2", "1")];
    assert_eq!(left_to_right(&generated(three(STRIP, strip, CoreOrder::PlugPins), "-T1")), "3 1 2");
}

/// The connections of one source stay together, the first drawn source first.
#[test]
fn a_cable_with_several_sources_goes_device_by_device() {
    let coils = [("coil", "-K1", ""), ("coil", "-K2", ""), ("coil", "-K1", "")];
    let mut prj = three(coils, [("coil", "-K9", ""); 3], CoreOrder::Source);
    let id = prj.new_id();
    prj.cables.push(Cable { id, tag: CABLE.into(), cores: "1 2 3".into(), ..Default::default() });
    let conns = drawn(&prj);
    let keys: Vec<_> = conns.iter().map(|c| c.key).collect();
    let places = plan_new(&prj, &conns, CABLE, &keys);
    apply_new(&mut prj, &conns, CABLE, &places);
    assert_eq!(left_to_right(&prj), "1 3 2");
}

/// F09.10: the cores of a cable beside those of its part; without data of the part there is no answer, not a good one.
#[test]
fn the_cores_are_compared_with_those_of_the_part() {
    let mut prj = motor("BN BK GY VT BK", "1.5", ["BN", "BK", "GY", "VT"]);
    let of = |prj: &Project| openecraft_core::core_rules::against_part(prj, &prj.cables[0]);
    assert_eq!(of(&prj), None, "no part");
    for (number, data) in [("FOUR", "Cores: BN BK GY GNYE"), ("BARE", "Cross-section: 1.5 mm²"), ("SAME", "Cores: VT BK GY BK BN")] {
        prj.parts.push(openecraft_core::parts::Part { number: number.into(), group: "Cables".into(), tech_data: data.into(), ..Default::default() });
    }
    prj.cables[0].part = "FOUR".into();
    let found = of(&prj).unwrap();
    assert_eq!(found.in_part, [true, true, true, false, false], "the second BK is one too many");
    assert_eq!(found.missing, ["GNYE"]);
    prj.cables[0].part = "SAME".into();
    let found = of(&prj).unwrap();
    assert!(found.in_part.iter().all(|x| *x) && found.missing.is_empty(), "in any order");
    for part in ["BARE", "UNKNOWN"] {
        prj.cables[0].part = part.into();
        assert_eq!(of(&prj), None, "{part}");
    }
}
