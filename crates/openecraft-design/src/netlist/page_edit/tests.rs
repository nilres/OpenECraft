use super::*;
use crate::geom::p;

fn symbol(prj: &mut Project, sym: &str, pos: P, rot: u8, tag: &str) -> usize {
    let pins = crate::symbols::builtin(sym).unwrap().pins.iter().map(|x| x.label.to_string()).collect();
    let id = prj.new_id();
    prj.pages[0].symbols.push(SymbolInst { id, sym: sym.into(), pos, rot, tag: tag.into(), pins, ..Default::default() });
    prj.pages[0].symbols.len() - 1
}

fn wire(prj: &mut Project, a: P, b: P, cable: &str) {
    let id = prj.new_id();
    prj.pages[0].wires.push(Wire { id, a, b, cable: cable.into(), ..Default::default() });
}

/// Where the first connection point of symbol `at` is.
fn first_pin(prj: &Project, at: usize) -> P {
    let s = &prj.pages[0].symbols[at];
    prj.symbol(&s.sym).unwrap().pin_world(0, s.pos, s.rot, s.mirror)
}

/// -K1 and -K2 joined by the two wires of -W1, and -K3 beside them.
fn project() -> Project {
    let mut prj = Project::default();
    for (x, tag) in [(60.0, "-K1"), (140.0, "-K2"), (220.0, "-K3")] {
        symbol(&mut prj, "coil", p(x, 70.0), 0, tag);
    }
    wire(&mut prj, p(60.0, 66.0), p(140.0, 66.0), "-W1");
    wire(&mut prj, p(60.0, 74.0), p(140.0, 74.0), "-W1");
    prj
}

/// [`same_connections`] of the first page after `edit`.
fn same(prj: &Project, edit: impl FnOnce(&mut Project)) -> bool {
    let mut now = prj.clone();
    edit(&mut now);
    same_connections(&now, &prj.pages[0], &now.pages[0])
}

/// -K2 at `x` with the ends of its wires.
fn move_second(prj: &mut Project, x: f32) {
    let page = &mut prj.pages[0];
    page.symbols[1].pos.x = x;
    page.wires[0].b.x = x;
    page.wires[1].b.x = x;
}

#[test]
fn a_move_that_keeps_the_wires_connected_keeps_the_connections() {
    let prj = project();
    assert!(same(&prj, |_| {}));
    assert!(same(&prj, |now| move_second(now, 150.0)));
    // Beside the cable: a symbol moved, and one wired.
    assert!(same(&prj, |now| now.pages[0].symbols[2].pos.x = 230.0));
    assert!(same(&prj, |now| wire(now, p(220.0, 66.0), p(220.0, 40.0), "")));
}

#[test]
fn an_edit_of_what_the_wires_of_a_cable_join_is_seen() {
    let prj = project();
    // Another order of the connection points, a symbol moved off its wires, a wire deleted, one reconnected.
    assert!(!same(&prj, |now| move_second(now, 20.0)));
    assert!(!same(&prj, |now| now.pages[0].symbols[1].pos.x = 150.0));
    assert!(!same(&prj, |now| drop(now.pages[0].wires.remove(0))));
    assert!(!same(&prj, |now| now.pages[0].wires[0].b = p(220.0, 66.0)));
    // A third device on the wires, another cable.
    assert!(!same(&prj, |now| wire(now, p(140.0, 66.0), p(220.0, 66.0), "")));
    assert!(!same(&prj, |now| now.pages[0].wires[0].set_cable("-W2")));
}

#[test]
fn a_cable_on_a_potential_looks_at_the_other_places_of_it() {
    let mut prj = project();
    let mut ends = Vec::new();
    for y in [66.0, 120.0] {
        let at = symbol(&mut prj, "pot_24", p(30.0, y), 3, "");
        prj.pages[0].symbols[at].label = "+24V".into();
        ends.push(first_pin(&prj, at));
    }
    // A device wired to the potential at another place: beside the cable, but on its net.
    let other = |now: &mut Project| {
        let device = symbol(now, "coil", p(90.0, 124.0), 0, "-K4");
        let pin = first_pin(now, device);
        wire(now, ends[1], pin, "");
    };
    assert!(same(&prj, other), "the potential is not on the cable yet");
    wire(&mut prj, ends[0], p(60.0, 66.0), "");
    assert!(!same(&prj, other));
    assert!(same(&prj, |now| move_second(now, 150.0)));
}

#[test]
fn a_page_with_drawn_targets_is_left_to_the_netlist_once_its_cable_moves() {
    let mut prj = project();
    prj.pages[0].values.set_use_drawn_wire_targets(true);
    assert!(same(&prj, |now| now.pages[0].symbols[2].pos.x = 230.0));
    assert!(!same(&prj, |now| move_second(now, 150.0)));
}

#[test]
fn an_id_there_twice_is_left_to_the_netlist() {
    let mut prj = project();
    prj.pages[0].symbols[2].id = prj.pages[0].symbols[0].id;
    assert!(!same(&prj, |_| {}));
}

/// [`same_cored`] of the first page after `edit`, with the connection points `ends` of core rows and pre-planned points.
fn same_cores(prj: &Project, ends: &[End], edit: impl FnOnce(&mut Project)) -> bool {
    let mut now = prj.clone();
    edit(&mut now);
    same_cored(&now, &[(&prj.pages[0], &now.pages[0])], &|| ends.iter().copied().collect())
}

#[test]
fn the_cores_are_kept_by_an_edit_beside_every_net_a_core_can_be_on() {
    let prj = project();
    assert!(same_cores(&prj, &[], |_| {}));
    assert!(same_cores(&prj, &[], |now| move_second(now, 150.0)));
    // -K3 moved, and wired to a device of its own: no net of a cable.
    assert!(same_cores(&prj, &[], |now| now.pages[0].symbols[2].pos.x = 230.0));
    assert!(same_cores(&prj, &[], |now| {
        let device = symbol(now, "coil", p(300.0, 70.0), 0, "-K5");
        let (a, b) = (first_pin(now, 2), first_pin(now, device));
        wire(now, a, b, "");
    }));
    // What the wires of the cable join, as `same_connections` sees it.
    assert!(!same_cores(&prj, &[], |now| now.pages[0].symbols[1].pos.x = 150.0));
    assert!(!same_cores(&prj, &[], |now| now.pages[0].wires[0].set_cable("-W2")));
}

#[test]
fn an_edit_of_a_core_row_end_a_potential_or_a_pre_planned_point_is_seen() {
    let prj = project();
    let k3 = (prj.pages[0].symbols[2].id, 0);
    // A core row carries a connection of -K3: moving it off its place may change it.
    let wired = |now: &mut Project| {
        let device = symbol(now, "coil", p(300.0, 70.0), 0, "-K5");
        let (a, b) = (first_pin(now, 2), first_pin(now, device));
        wire(now, a, b, "");
    };
    assert!(!same_cores(&prj, &[k3], wired));
    // A potential joins the other places of it: seen where one of them is on a cable.
    let at = |now: &mut Project, x: f32, of: usize| {
        let pot = symbol(now, "pot_24", p(x, 30.0), 3, "");
        now.pages[0].symbols[pot].label = "+24V".into();
        let (a, b) = (first_pin(now, pot), first_pin(now, of));
        wire(now, a, b, "");
    };
    assert!(same_cores(&prj, &[], |now| at(now, 220.0, 2)));
    let mut fed = prj.clone();
    at(&mut fed, 60.0, 0);
    assert!(!same_cores(&fed, &[], |now| at(now, 220.0, 2)));
    // On the potential of a cable a move alone may change the order of its places.
    at(&mut fed, 220.0, 2);
    assert!(!same_cores(&fed, &[], |now| now.pages[0].symbols[2].pos.y += 4.0));
    // The same where a core row carries the connection of the potential, not a wire.
    let mut rowed = prj.clone();
    at(&mut rowed, 220.0, 2);
    let end = (rowed.pages[0].symbols[2].id, 0);
    let far = |now: &mut Project| {
        let device = symbol(now, "coil", p(300.0, 70.0), 0, "-K5");
        at(now, 300.0, device);
    };
    assert!(same_cores(&rowed, &[], far));
    assert!(!same_cores(&rowed, &[end], far));
    // A pre-planned point added.
    assert!(!same_cores(&prj, &[], |now| {
        let id = now.new_id();
        now.pages[0].conn_defs.push(crate::model::ConnDef { id, ..Default::default() });
    }));
}

/// Wherever the scan of a page joins a core to a potential or an interruption point, the walk from the cores finds it:
/// on random pages of wires, terminals, crossings and symbols that join their points, close together.
#[test]
fn a_core_on_a_name_is_found_on_every_page() {
    let mut seed = 7_u64;
    let mut below = |n: u64| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) % n
    };
    let keys = ["coil", "no", "term", "term_pe", "pot_24", "pot_0v", "intr", "psu"];
    let joining = crate::symbols::library().iter().filter(|d| !d.bridges.is_empty() && !d.func.is_feedthrough()).map(|d| d.key).take(6);
    let keys: Vec<&str> = keys.into_iter().chain(joining).collect();
    let (mut joined, mut apart) = (0, 0);
    for _ in 0..600 {
        let mut prj = Project::default();
        let at = |below: &mut dyn FnMut(u64) -> u64| p(20.0 + 4.0 * below(12) as f32, 20.0 + 4.0 * below(12) as f32);
        for i in 0..6 {
            let (q, rot, key) = (at(&mut below), below(4) as u8, keys[below(keys.len() as u64) as usize]);
            let s = symbol(&mut prj, key, q, rot, &format!("-K{i}"));
            prj.pages[0].symbols[s].label = format!("N{i}");
        }
        for _ in 0..9 {
            let (a, mut b) = (at(&mut below), at(&mut below));
            if below(2) == 0 { b.x = a.x } else { b.y = a.y }
            if !a.same(b) {
                wire(&mut prj, a, b, "");
            }
        }
        for _ in 0..2 {
            let pos = at(&mut below);
            let kind = if below(2) == 0 { crate::model::JunctionKind::Crossing } else { crate::model::JunctionKind::Bridge };
            prj.pages[0].junctions.push(crate::model::Junction { pos, kind, ..Default::default() });
        }
        let (table, page) = (prj.symbol_table(), prj.pages[0].clone());
        let all = groups(&prj, &page).unwrap();
        let mut check = |on_name: bool, found: bool, what: &str| {
            assert!(!on_name || found, "{what}: {page:?}");
            *if on_name { &mut joined } else { &mut apart } += usize::from(on_name == found);
        };
        for g in all.values() {
            for w in &g.wires {
                let mut pg = page.clone();
                pg.wires.iter_mut().filter(|o| o.id == w.id).for_each(|o| o.set_cable("-W1"));
                check(!g.names.is_empty(), cores_on_names(&prj, &table, &pg, &HashSet::new()), "a wire");
            }
            for end in &g.points {
                check(!g.names.is_empty(), cores_on_names(&prj, &table, &page, &HashSet::from([*end])), "a point");
            }
        }
    }
    assert!(joined > 500 && apart > 500, "{joined} joined, {apart} apart");
}
