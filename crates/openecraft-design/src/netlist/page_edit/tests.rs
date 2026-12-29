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
    let ends = [prj.pages[0].symbols[0].id, prj.pages[0].symbols[2].id].map(|id| Some(crate::model::connection::PinKey(id, 0)));
    assert!(!same_cores(&prj, &[], |now| {
        let id = now.new_id();
        now.pages[0].conn_defs.push(ConnDef { id, from: ends[0], to: ends[1], ..Default::default() });
    }));
}

#[test]
fn a_definition_point_on_a_wire_joins_nothing() {
    let mut prj = project();
    let (id, line) = (prj.new_id(), prj.pages[0].wires[0].id);
    prj.pages[0].conn_defs.push(ConnDef { id, line, pos: p(100.0, 66.0), t: 0.5, number: "7".into(), ..Default::default() });
    // It goes with its wire, gets another number, goes.
    assert!(same_cores(&prj, &[], |now| {
        move_second(now, 150.0);
        now.pages[0].conn_defs[0].pos.x = 105.0;
    }));
    assert!(same_cores(&prj, &[], |now| now.pages[0].conn_defs[0].number = "8".into()));
    assert!(same_cores(&prj, &[], |now| now.pages[0].conn_defs.clear()));
}

#[test]
fn a_junction_moved_is_seen_where_the_wires_of_a_cable_are_traced() {
    let junction = |kind| {
        let mut prj = project();
        prj.pages[0].junctions.push(crate::model::Junction { id: 900, pos: p(300.0, 30.0), kind, ..Default::default() });
        prj
    };
    let moved = |now: &mut Project| now.pages[0].junctions[0].pos.x = 310.0;
    // A corner is wired into only; a T-junction leads the wires of the page.
    assert!(same_cores(&junction(crate::model::JunctionKind::Corner), &[], moved));
    let mut tee = junction(crate::model::JunctionKind::Tee);
    assert!(!same_cores(&tee, &[], moved));
    // No cable on the page.
    tee.pages[0].wires.iter_mut().for_each(|w| w.set_cable(""));
    assert!(same_cores(&tee, &[], moved));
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

/// What is kept of the pages gives what reading all of them anew gives, whatever changed since, and an edit of a page has
/// that page alone read again.
#[test]
fn what_is_kept_of_the_pages_is_what_they_hold() {
    let mut seed = 11_u64;
    let mut below = |n: usize| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((seed >> 33) % n as u64) as usize
    };
    // Every page: -K1 and -K2 on the cable -W1, -K3 on a potential.
    let mut first = project();
    let pot = symbol(&mut first, "pot_24", p(220.0, 30.0), 3, "");
    first.pages[0].symbols[pot].label = "+24V".into();
    let (a, b) = (first_pin(&first, pot), first_pin(&first, 2));
    wire(&mut first, a, b, "");
    let page = first.pages[0].clone();
    for _ in 1..6 {
        first.pages.push(page.clone());
    }
    let k3 = (page.symbols[2].id, 0);
    // Whether a core is on a name, with what is kept and anew, and how many pages were read for it.
    let ask = |known: &mut Known, prj: &Project, ends: &HashSet<End>| {
        let table = prj.symbol_table();
        known.follow(prj);
        let kept = known.any_core_on_a_name(prj, &table, ends);
        let anew = prj.pages.iter().any(|pg| cores_on_names(prj, &table, pg, ends));
        assert_eq!(known.pages.iter().any(|k| k.view), prj.pages.iter().any(has_view));
        assert_eq!(known.pages.iter().map(|k| k.planned.len()).sum::<usize>(), 2 * prj.pages.iter().flat_map(|pg| &pg.conn_defs).filter(|cd| cd.planned().is_some()).count());
        assert_eq!(kept, anew);
        kept
    };
    let mut known = Known::default();
    let none = HashSet::new();
    assert!(!ask(&mut known, &first, &none), "no cable is on the potential");
    let mut one = first.clone();
    one.pages[3].symbols[0].pos.y += 4.0;
    known.follow(&one);
    assert_eq!(known.pages.iter().filter(|k| k.core_on_a_name.is_none()).count(), 1, "the page edited alone is read");
    assert!(!ask(&mut known, &one, &none));

    let (mut prj, mut ends) = (first.clone(), none.clone());
    let mut undo = Vec::new();
    let (mut yes, mut no) = (0, 0);
    for _ in 0..400 {
        let before = prj.clone();
        let at = below(prj.pages.len());
        match below(12) {
            0 => prj.pages[at].wires.iter_mut().for_each(|w| w.set_cable("-W1")),
            1..=3 => prj.pages[at].wires.last_mut().unwrap().set_cable(""),
            4 => ends = if ends.is_empty() { HashSet::from([k3]) } else { none.clone() },
            5 => {
                // The schematics of the project not analysed, or analysed again.
                if prj.page_types.is_empty() {
                    let own = crate::model::page_types::builtin("schematic").unwrap();
                    prj.page_types.push(crate::model::page_types::PageType { analysed: false, ..own });
                } else {
                    prj.page_types.clear();
                }
            }
            6 if prj.pages.len() < 8 => prj.pages.push(page.clone()),
            7 if prj.pages.len() > 3 => _ = prj.pages.remove(at),
            8 => {
                let end = |at: usize| Some(crate::model::connection::PinKey(page.symbols[at].id, 0));
                let (from, to) = (end(0), end(1));
                prj.pages[at].conn_defs.push(crate::model::ConnDef { id: 9_000, from, to, ..Default::default() });
            }
            9 => {
                let role = if prj.pages[at].symbols[2].box_role == DeviceBoxRole::View { Default::default() } else { DeviceBoxRole::View };
                prj.pages[at].symbols[2].box_role = role;
            }
            _ => prj = undo.pop().unwrap_or(prj),
        }
        undo.push(before);
        *if ask(&mut known, &prj, &ends) { &mut yes } else { &mut no } += 1;
    }
    assert!(yes > 50 && no > 50, "{yes} on a name, {no} not");
}
