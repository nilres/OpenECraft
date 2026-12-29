use openecraft_core::routing3d::glands::*;
// uses of the module
use openecraft_core::routing3d::{accessories, cable_diameter};
use openecraft_core::geom::p;
use openecraft_core::model::Project;
use openecraft_core::netlist;
use openecraft_core::panel::{self, Face};
use openecraft_core::analysis::Analysis;
use openecraft_core::model::Cable;

/// Two of the four cores of the demo's motor cable as a cable -W2 of its own: a second
/// cable out of +CAB1, which has one gland.
fn split(prj: &mut Project) {
    let part = prj.parts.iter().find(|p| p.number == "GEN.CBL-4G1.5").unwrap().clone();
    let id = prj.new_id();
    prj.cables.push(Cable { id, tag: "-W2".into(), cable_type: part.type_number.clone(), cores: part.tech_value("Cores").unwrap_or_default().into(), cross_section: part.tech_value("Cross-section").unwrap_or_default().into(), length: 15.0, part: part.number.clone(), ..Default::default() });
    let page = prj.pages.iter().position(|p| p.name == "2").unwrap();
    let wires: std::collections::BTreeSet<u64> = prj.pages[page].wires.iter().filter(|w| w.cable == "-W1").map(|w| w.id).take(2).collect();
    assert_eq!(openecraft_core::ops::assign_cores(prj, page, &wires, "-W2"), 2);
    // The rows follow the wires as an edit step makes them (plan 2.29): the cores are read from them.
    openecraft_core::line::sync(prj);
}

#[test]
fn a_new_cable_out_of_an_enclosure_gets_a_gland_of_its_size() {
    let before = openecraft_core::sample::demo_project();
    assert!(before.layout.auto_glands, "on by default");
    let mut prj = before.clone();
    split(&mut prj);
    // A branch limited to a working section leaves the layout to the project.
    let mut limited = prj.clone();
    limited.subprojects.limit = Some(openecraft_core::model::subproject::HeldSection { project: prj.info.id.clone(), ..Default::default() });
    assert!(follow(&mut limited, &before, None).added.is_empty());
    let added = follow(&mut prj, &before, None).added;
    assert_eq!(added.len(), 1);
    let e = &prj.layout.enclosures[0];
    let g = e.item(added[0]).unwrap();
    assert_eq!(g.face, Face::Bottom);
    // Of the size of the cable, clear of the gland there was.
    let d = cable_diameter(prj.cables.iter().find(|c| c.tag == "-W2").unwrap());
    let (lo, hi) = panel::clamping_range(&prj, &g.part).unwrap();
    assert!(d >= lo && d <= hi, "{d} in {lo} – {hi}");
    let other = e.items.iter().find(|i| i.face == Face::Bottom && i.id != g.id).unwrap();
    assert!(g.x >= other.x + other.w || g.x + g.w <= other.x || g.y >= other.y + other.h || g.y + g.h <= other.y);
    // Both cables are routed, each through a gland.
    let an = Analysis::build(&prj);
    assert!(["-W1", "-W2"].iter().all(|k| an.routing.item(k).unwrap().routed()), "{:?}", an.routing.problems);
    // Nothing more without a change; a gland removed by hand stays removed while only
    // the layout changes, and comes back with the next change of the cables.
    let same = prj.clone();
    assert!(follow(&mut prj, &same, None).added.is_empty());
    let mut removed = prj.clone();
    removed.layout.enclosures[0].items.retain(|i| i.id != added[0]);
    assert!(follow(&mut removed, &prj, None).added.is_empty());
    let kept = removed.clone();
    removed.cables[0].length += 1.0;
    assert_eq!(follow(&mut removed, &kept, None).added.len(), 1);
}

#[test]
fn an_edit_of_pages_beside_the_cores_adds_no_gland_and_one_of_their_wires_does() {
    let before = openecraft_core::sample::demo_project();
    let mut prj = before.clone();
    split(&mut prj);
    let added = follow(&mut prj, &before, None).added;
    assert_eq!(added.len(), 1);
    // The gland of -W2 removed by hand: the next edit that changes what its cores join brings it back.
    prj.layout.enclosures[0].items.retain(|i| i.id != added[0]);
    let page = prj.pages.iter().position(|p| p.name == "2").unwrap();
    let ids = [prj.pages[page].id];
    // A wire drawn apart from everything: no net of a core changes, the netlists are not built.
    let mut beside = prj.clone();
    let id = beside.new_id();
    beside.pages[page].wires.push(openecraft_core::model::Wire { id, a: p(1000.0, 1000.0), b: p(1020.0, 1000.0), ..Default::default() });
    let mut moved = beside.clone();
    assert!(follow(&mut beside, &prj, Some(&ids)).added.is_empty());
    // The same edit with one of the layout in its step: the gland comes back, as before.
    moved.layout.enclosures[0].name.push('X');
    assert_eq!(follow(&mut moved, &prj, Some(&ids)).added.len(), 1);
    // One wire of -W2 taken off it: the same glands as a comparison of the whole project gives.
    let mut cored = prj.clone();
    cored.pages[page].wires.iter_mut().find(|w| w.cable == "-W2").unwrap().set_cable("");
    let mut whole = cored.clone();
    assert_eq!(follow(&mut cored, &prj, Some(&ids)).added.len(), 1);
    assert_eq!(follow(&mut whole, &prj, None).added.len(), 1);
    assert_eq!(cored.layout, whole.layout);
}

#[test]
fn without_the_option_glands_are_added_only_on_request() {
    let mut before = openecraft_core::sample::demo_project();
    before.layout.auto_glands = false;
    let mut prj = before.clone();
    split(&mut prj);
    assert!(follow(&mut prj, &before, None).added.is_empty());
    assert_eq!(add_missing(&mut prj).added.len(), 1);
    assert!(add_missing(&mut prj).added.is_empty());
    // Stored only where it is off.
    let text = serde_json::to_string(&before.layout).unwrap();
    assert!(text.contains("\"auto_glands\":false"));
    assert!(!serde_json::to_string(&openecraft_core::panel::Layout::default()).unwrap().contains("auto_glands"));
    let back: openecraft_core::panel::Layout = serde_json::from_str("{}").unwrap();
    assert!(back.auto_glands);
}

#[test]
fn glands_by_the_size_of_the_cable() {
    let prj = Project::default();
    assert_eq!(gland_for(&prj, 7.0).as_deref(), Some("GEN.GLAND-M16"));
    assert_eq!(gland_for(&prj, 15.0).as_deref(), Some("GEN.GLAND-M25"));
    assert_eq!(gland_for(&prj, 70.0).as_deref(), Some("GEN.GLAND-M63"));
}

#[test]
fn a_full_face_sends_the_gland_to_the_next_and_a_cable_without_place_is_reported() {
    let mut prj = openecraft_core::sample::demo_project();
    let part = gland_for(&prj, 10.0).unwrap();
    let fill = |prj: &mut Project, face: Face| while put_into(prj, 0, &part, face).is_some() {};
    let need = [Need { cable: "-W9".into(), diameter: 10.0, room: false, below: false }];
    // The bottom full: into the roof.
    fill(&mut prj, Face::Bottom);
    let mut out = Glands::default();
    add(&mut prj, 0, &need, &mut out);
    assert_eq!(out.added.len(), 1);
    assert_eq!(prj.layout.enclosures[0].item(out.added[0]).unwrap().face, Face::Roof);
    // Every face full: reported, with the enclosure.
    for f in faces_for(&prj, 0, &need[0]) {
        fill(&mut prj, f);
    }
    let mut out = Glands::default();
    add(&mut prj, 0, &need, &mut out);
    assert!(out.added.is_empty());
    assert_eq!(out.unplaced, [Unplaced { cable: "-W9".into(), enclosure: prj.layout.enclosures[0].name.clone() }]);
    // A cable into the room of a standing cabinet leaves through its roof first, never
    // through its bottom; one into the field through its bottom first.
    let room = Need { cable: "-W9".into(), diameter: 10.0, room: true, below: false };
    let faces = faces_for(&prj, 0, &room);
    assert_eq!(faces[0], Face::Roof);
    assert!(!faces.contains(&Face::Bottom));
    assert_eq!(faces_for(&prj, 0, &need[0])[..2], [Face::Bottom, Face::Roof]);
    // No side glands in a shallow enclosure, no rear ones in one hanging on the wall; there
    // into the room through the bottom only towards a place below it.
    prj.layout.enclosures[0].depth = 95.0;
    for i in panel::lineup_of(&prj.layout, 0).into_iter().chain([0]) {
        prj.layout.enclosures[i].elevation = Some(1000.0);
    }
    assert_eq!(faces_for(&prj, 0, &room), [Face::Roof]);
    assert_eq!(faces_for(&prj, 0, &Need { below: true, ..room.clone() }), [Face::Bottom, Face::Roof]);
    assert_eq!(faces_for(&prj, 0, &need[0]), [Face::Bottom, Face::Roof]);
}

#[test]
fn a_cabinet_against_a_wall_of_its_room_takes_no_rear_glands() {
    let mut prj = openecraft_core::sample::example("electrical_room").unwrap();
    let layout = &prj.layout;
    let k = (0..layout.enclosures.len()).find(|&i| !layout.enclosures[i].is_room() && panel::room_of(layout, i).is_some() && panel::lineup_of(layout, i).first() == Some(&i)).unwrap();
    let ri = panel::room_of(layout, k).unwrap();
    let (lo, hi) = panel::bounds(&panel::outline(&layout.enclosures[ri]));
    let room = Need { cable: "-W9".into(), diameter: 10.0, room: true, below: false };
    let x = (lo[0] + hi[0]) / 2.0 - prj.layout.enclosures[k].width / 2.0;
    prj.layout.enclosures[k].site = Some(panel::SitePlace { x, z: lo[1], angle: 0.0 });
    assert!(!faces_for(&prj, k, &room).contains(&Face::Rear));
    prj.layout.enclosures[k].site = Some(panel::SitePlace { x, z: lo[1] + 500.0, angle: 0.0 });
    assert!(faces_for(&prj, k, &room).contains(&Face::Rear));
}

#[test]
fn a_device_on_the_roof_of_the_room_is_above_a_hanging_cabinet() {
    let mut prj = openecraft_core::sample::example("electrical_room").unwrap();
    let ri = prj.layout.enclosures.iter().position(|e| e.is_room()).unwrap();
    let it = panel::new_accessory(&mut prj, "GEN.LAMP-CEILING-LED", Face::RoofTop, p(500.0, 500.0));
    let mut it = it;
    it.tag = "-X99".into();
    it.kind = panel::ItemKind::Device;
    it.y = 9000.0;
    prj.layout.enclosures[ri].items.push(it);
    assert_eq!(height_of(&prj, "-X99"), Some(prj.layout.enclosures[ri].height));
}

/// The pages of `now` that are others than in `before`.
fn edited(before: &Project, now: &Project) -> Vec<u64> {
    before.pages.iter().zip(&now.pages).filter(|(a, b)| a != b).map(|(a, _)| a.id).collect()
}

/// The glands the cables of `prj` need, whatever glands it has: number, size and faces of all of them, placed anew.
fn glands_needed(prj: &Project) -> (Vec<(usize, String, Face)>, Vec<Unplaced>) {
    let mut bare = prj.clone();
    let numbers: Vec<Vec<u64>> = (0..bare.layout.enclosures.len()).map(|k| accessories(&bare, k, "Cable gland").iter().map(|g| g.id).collect()).collect();
    for (e, ids) in bare.layout.enclosures.iter_mut().zip(numbers) {
        e.items.retain(|i| !ids.contains(&i.id));
    }
    let out = add_missing(&mut bare);
    let mut placed: Vec<_> = bare.layout.enclosures.iter().enumerate().flat_map(|(k, e)| e.items.iter().filter(|i| out.added.contains(&i.id)).map(move |i| (k, i.part.to_string(), i.face))).collect();
    placed.sort_by_key(|g| format!("{g:?}"));
    (placed, out.unplaced)
}

/// Random edits, each compared with the whole search: where the pages tell that no core is concerned the cables need the
/// glands they needed, else the same glands are added. Gives how many edits the pages alone decided, and how many changed
/// what the cables need.
fn compare_edits(mut prj: Project, rounds: usize, seed: u64) -> (usize, usize) {
    let mut state = seed;
    let mut below = |n: usize| {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((state >> 33) % n.max(1) as u64) as usize
    };
    prj.sync_device_ids();
    add_missing(&mut prj);
    assert!(!glands_needed(&prj).0.is_empty(), "no cable needs a gland");
    let (mut decided, mut changed) = (0, 0);
    let mut undo: Vec<Project> = Vec::new();
    let start = prj.clone();
    for round in 0..rounds {
        // First a whole cable cut, one page after the other, each in the whole project; from it again before the edits have
        // cut all its cables.
        let first = round < 10;
        if first || round % 25 == 0 {
            prj = start.clone();
            undo.clear();
        }
        let before = prj.clone();
        let pages: Vec<usize> = (0..prj.pages.len()).filter(|&i| !prj.pages[i].symbols.is_empty() && !prj.pages[i].wires.is_empty()).collect();
        // Every other edit on a page with a cable, on one of its devices or wires where there is one.
        let cabled: Vec<usize> = pages.iter().copied().filter(|&i| prj.pages[i].wires.iter().any(|w| !w.cable.is_empty())).collect();
        let near = round % 2 == 0 && !cabled.is_empty();
        let page = if first && !cabled.is_empty() { cabled[round / 2 % cabled.len()] } else if near { cabled[below(cabled.len())] } else { pages[below(pages.len())] };
        let tags: Vec<String> = prj.names.keys().cloned().collect();
        let cables: Vec<String> = prj.cables.iter().map(|c| c.tag.clone()).chain([String::new()]).collect();
        let (sym, wire) = (below(prj.pages[page].symbols.len()), below(prj.pages[page].wires.len()));
        let (tag, cable) = (tags[below(tags.len())].clone(), cables[below(cables.len())].clone());
        let edit = if first { 11 + round % 2 } else { below(13) };
        match edit {
            0 => prj.pages[page].symbols[sym].set_tag(format!("-Z{round}")),
            1 => prj.pages[page].symbols[sym].set_tag(tag),
            2 | 3 => {
                let mut s = prj.pages[page].symbols[sym].clone();
                s.id = prj.new_id();
                s.set_tag(if edit == 2 { format!("-Y{round}") } else { tag });
                s.pos.x += 4.0 * below(3) as f32;
                prj.pages[page].symbols.push(s);
            }
            4 => _ = prj.pages[page].symbols.remove(sym),
            5 | 6 => {
                let by = p(4.0 * below(30) as f32 - 60.0, 0.0);
                let pg = &mut prj.pages[page];
                let from = pg.symbols[sym].pos;
                pg.symbols[sym].pos = from + by;
                // With the wires at it, as the editor drags it, or without.
                if edit == 6 {
                    for w in &mut pg.wires {
                        for q in [&mut w.a, &mut w.b] {
                            if (q.x - from.x).abs() < 12.0 && (q.y - from.y).abs() < 12.0 {
                                *q = *q + by;
                            }
                        }
                    }
                }
            }
            7 => _ = prj.pages[page].wires.remove(wire),
            8 => prj.pages[page].wires[wire].set_cable(cable),
            // The whole cable off its wires, or its wires deleted.
            11 | 12 => {
                let from = prj.pages[page].wires.iter().find(|w| !w.cable.is_empty()).map(|w| w.cable.to_string());
                let of_it = |w: &openecraft_core::model::Wire| Some(w.cable.as_str()) == from.as_deref();
                if edit == 11 {
                    prj.pages[page].wires.iter_mut().filter(|w| of_it(w)).for_each(|w| w.set_cable(""));
                } else {
                    prj.pages[page].wires.retain(|w| !of_it(w));
                }
            }
            9 => {
                // A device into another enclosure, or out of all of them.
                let from = below(prj.layout.enclosures.len());
                let devices: Vec<usize> = prj.layout.enclosures[from].items.iter().enumerate().filter(|(_, i)| i.kind == panel::ItemKind::Device).map(|(i, _)| i).collect();
                if let Some(&i) = devices.get(below(devices.len())) {
                    let item = prj.layout.enclosures[from].items.remove(i);
                    let to = below(prj.layout.enclosures.len() + 1);
                    if let Some(e) = prj.layout.enclosures.get_mut(to) {
                        e.items.push(item);
                    }
                }
            }
            _ => {
                if let Some(back) = undo.pop() {
                    prj = back;
                }
            }
        }
        // The definition points go with their wires, as in every step of the editor.
        openecraft_core::conndef::follow(&mut prj, &before, None);
        let ids = edited(&before, &prj);
        prj.sync_device_ids();
        // What the callers name pages for: no device row changed.
        let named = (prj.devices == before.devices && prj.parts == before.parts).then_some(ids.as_slice());
        let mut whole = prj.clone();
        let all = add_missing(&mut whole);
        let built = netlist::built();
        let quick = follow(&mut prj, &before, named);
        let searched = netlist::built() > built;
        let (need, needed) = (glands_needed(&prj), glands_needed(&before));
        changed += usize::from(need != needed);
        if searched {
            assert_eq!((&quick, &prj.layout), (&all, &whole.layout), "round {round}, edit {edit}");
        } else if before.layout == prj.layout {
            decided += usize::from(!ids.is_empty());
            assert_eq!(need, needed, "round {round}, edit {edit} on page {}: the pages did not tell", before.pages[page].name);
            assert_eq!(whole.layout, prj.layout, "round {round}, edit {edit}: a gland is missing");
        }
        // The next edit starts from what the cables need.
        prj = whole;
        if edit != 10 {
            undo.push(before);
        }
    }
    (decided, changed)
}

/// The demo with a cable on the potential of its control circuit: a core that runs over pages.
fn with_a_core_on_a_potential() -> Project {
    let mut prj = openecraft_core::sample::demo_project();
    split(&mut prj);
    let page = prj.pages.iter().position(|p| p.name == "3").unwrap();
    prj.pages[page].wires.iter_mut().take(3).for_each(|w| w.set_cable("-W2"));
    openecraft_core::line::sync(&mut prj);
    prj
}

#[test]
fn random_edits_of_the_demo_give_the_glands_of_the_whole_search() {
    let mut demo = openecraft_core::sample::demo_project();
    split(&mut demo);
    let (decided, changed) = compare_edits(demo, 250, 1);
    assert!(decided > 10 && changed > 0, "{decided} decided, {changed} changed");
}

#[test]
fn random_edits_beside_a_core_on_a_potential_give_the_glands_of_the_whole_search() {
    let (decided, changed) = compare_edits(with_a_core_on_a_potential(), 250, 2);
    assert!(decided > 10 && changed > 0, "{decided} decided, {changed} changed");
}

/// An example project by its key.
fn example(key: &str) -> Project {
    (openecraft_core::sample::EXAMPLES.iter().find(|e| e.key == key).unwrap().build)()
}

#[test]
fn random_edits_of_a_cabinet_line_up_give_the_glands_of_the_whole_search() {
    let (decided, changed) = compare_edits(example("cabinet_lineup"), 150, 3);
    assert!(decided > 10 && changed > 0, "{decided} decided, {changed} changed");
}

#[test]
fn random_edits_of_an_electrical_room_give_the_glands_of_the_whole_search() {
    let (decided, changed) = compare_edits(example("electrical_room"), 150, 4);
    assert!(decided > 10 && changed > 0, "{decided} decided, {changed} changed");
}

#[test]
fn random_edits_of_a_scale_project_give_the_glands_of_the_whole_search() {
    let (decided, changed) = compare_edits(openecraft_core::sample::scale_project(100), 150, 5);
    assert!(decided > 10 && changed > 0, "{decided} decided, {changed} changed");
}

/// A device beside the cables renamed, placed, moved and deleted builds no netlist, and neither does anything without an
/// enclosure; a device of the cable renamed does.
#[test]
fn an_edit_beside_the_cables_builds_no_netlist() {
    let mut prj = openecraft_core::sample::scale_project(100);
    prj.sync_device_ids();
    let built = |prj: &Project, page: usize, edit: &dyn Fn(&mut Project)| {
        let mut now = prj.clone();
        edit(&mut now);
        now.sync_device_ids();
        let before = netlist::built();
        follow(&mut now, prj, Some(&[prj.pages[page].id]));
        netlist::built() - before
    };
    // The first symbol of every kind of page: a potential on some, a device on others.
    for page in prj.pages.len() - 8..prj.pages.len() {
        assert_eq!(built(&prj, page, &|now| now.pages[page].symbols[0].set_tag("-Z1")), 0, "renamed on page {}", prj.pages[page].name);
        assert_eq!(built(&prj, page, &|now| now.pages[page].symbols[0].pos.x += 2.0), 0, "moved");
        assert_eq!(built(&prj, page, &|now| _ = now.pages[page].symbols.remove(0)), 0, "deleted");
        assert_eq!(built(&prj, page, &|now| {
            let id = now.new_id();
            let mut s = now.pages[page].symbols[0].clone();
            (s.id, s.pos.x) = (id, s.pos.x + 2.0);
            s.set_tag("-Z2");
            now.pages[page].symbols.push(s);
        }), 0, "placed");
    }
    // A push button moved with its two wires, whose numbers go along: the usual move.
    let page = prj.pages.iter().rposition(|pg| pg.symbols.iter().any(|s| s.tag.ends_with("-S4"))).unwrap();
    let button = prj.pages[page].symbols.iter().find(|s| s.tag.ends_with("-S4")).unwrap().id;
    let dragged = |now: &mut Project| {
        let sel = std::collections::BTreeSet::from([button]);
        let ends = openecraft_core::ops::attached_wire_ends(&now.symbol_table(), &now.pages[page], &sel);
        assert_eq!(ends.len(), 2);
        openecraft_core::ops::translate(&mut now.pages[page], &sel, &ends, p(0.0, 2.0));
        openecraft_core::conndef::follow(now, &prj, None);
        assert_ne!(now.pages[page].conn_defs, prj.pages[page].conn_defs, "a number went with its wire");
    };
    assert_eq!(built(&prj, page, &dragged), 0, "moved with its wires");
    let page = prj.pages.iter().position(|pg| pg.symbols.iter().any(|s| s.tag == "-M1") && pg.wires.iter().any(|w| !w.cable.is_empty())).unwrap();
    let motor = prj.pages[page].symbols.iter().position(|s| s.tag == "-M1").unwrap();
    let renamed = |now: &mut Project| now.pages[page].symbols[motor].set_tag("-M9");
    assert!(built(&prj, page, &renamed) > 0, "the motor of the cable");
    prj.layout.enclosures.clear();
    assert_eq!(built(&prj, page, &renamed), 0, "no enclosure to leave");
}

#[test]
fn an_added_gland_lies_within_the_flanges() {
    for (system, size) in [("", [800.0, 2000.0, 600.0]), ("baying", [800.0, 2000.0, 600.0]), ("compact", [600.0, 600.0, 250.0])] {
        let mut prj = Project::default();
        let mut e = panel::Enclosure { id: 1, name: "+CAB1".into(), width: size[0], height: size[1], depth: size[2], ..Default::default() };
        if !system.is_empty() {
            panel::apply_system(&mut e, system, Some((size[0], size[1], size[2])));
        }
        prj.layout.enclosures = vec![e].into();
        for _ in 0..3 {
            put_into(&mut prj, 0, "GEN.GLAND-M20", Face::Bottom).unwrap();
        }
        assert_eq!(panel::outside(&prj.layout.enclosures[0]), Vec::<u64>::new(), "{system}");
    }
}
