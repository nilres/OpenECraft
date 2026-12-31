use super::*;
use crate::geom::p;

/// `pages` pages with `per_page` terminal pairs joined by a wire each, one below the other: every wire is a
/// connection. Returns the wire IDs by page.
fn project(pages: usize, per_page: usize) -> (Project, Vec<Vec<u64>>) {
    let mut prj = Project::default();
    let first = prj.pages[0].clone();
    let mut ids = Vec::new();
    for pi in 0..pages {
        if pi > 0 {
            let id = prj.new_id();
            let mut page = first.clone();
            (page.id, page.name) = (id, (pi + 1).to_string());
            prj.pages.push(page);
        }
        let mut here = Vec::new();
        for i in 0..per_page {
            let y = 40.0 + 20.0 * i as f32;
            for x in [40.0, 120.0] {
                let id = prj.new_id();
                let sym = SymbolInst { id, sym: "term".into(), tag: "-X1".into(), pos: p(x, y), rot: 1, ..Default::default() };
                prj.pages[pi].symbols.push(sym);
            }
            let ends: Vec<_> = prj.pages[pi].symbols[2 * i..].iter().map(|s| {
                let d = prj.symbol(&s.sym).expect("terminal");
                (0..d.pins.len()).map(|k| d.pin_world(k, s.pos, s.rot, s.mirror)).collect::<Vec<_>>()
            }).collect();
            // The pins facing each other.
            let a = ends[0].iter().copied().max_by(|a, b| a.x.total_cmp(&b.x)).unwrap();
            let b = ends[1].iter().copied().min_by(|a, b| a.x.total_cmp(&b.x)).unwrap();
            let id = prj.new_id();
            prj.pages[pi].wires.push(Wire { id, a, b, ..Default::default() });
            here.push(id);
        }
        ids.push(here);
    }
    (prj, ids)
}

fn nets(prj: &Project) -> (Netlist, Netlist) {
    (Netlist::build(prj, false), Netlist::build(prj, true))
}

/// Runs `run` and returns its changes, checked against what the project says after it.
fn go(prj: &mut Project, run: &Run) -> Vec<(String, String)> {
    let (open, bridged) = nets(prj);
    let before = wire_numbers(prj, &open, None);
    let plan = plan(prj, &open, &bridged, run);
    let changes = plan.changes(prj);
    plan.apply(prj);
    let after = wire_numbers(prj, &open, None);
    let text = |m: &HashMap<u64, String>, id| m.get(&id).cloned().unwrap_or_default();
    for (_, id) in open.nets.iter().flat_map(|n| &n.wires) {
        let (old, new) = changes.iter().find(|c| c.wires.iter().any(|w| w.1 == *id)).map_or_else(|| (text(&before, *id), text(&before, *id)), |c| (c.old.clone(), c.new.clone()));
        assert_eq!((text(&before, *id), text(&after, *id)), (old, new), "the plan is what the run does");
    }
    changes.into_iter().map(|c| (c.old, c.new)).collect()
}

fn numbers(prj: &Project, ids: &[u64]) -> Vec<String> {
    let all = wire_numbers(prj, &Netlist::build(prj, false), None);
    ids.iter().map(|id| all.get(id).cloned().unwrap_or_default()).collect()
}

fn set_by_hand(prj: &mut Project, wire: u64, number: &str) {
    let open = Netlist::build(prj, false);
    let net = unit_of_wire(prj, &open, wire).unwrap();
    set(prj, &net, number, true);
}

#[test]
fn a_new_page_gets_the_next_free_numbers_and_no_old_one_changes() {
    let (mut prj, ids) = project(2, 3);
    let page = Run { wires: Some(wires_on_pages(&prj, &[1])), ..Default::default() };
    go(&mut prj, &page);
    assert_eq!(numbers(&prj, &ids[1]), ["1", "2", "3"]);
    // The page before is drawn later: only its wires get numbers.
    assert_eq!(go(&mut prj, &Run { overwrite: Overwrite::None, ..Default::default() }).len(), 3);
    assert_eq!((numbers(&prj, &ids[0]), numbers(&prj, &ids[1])), (vec!["4".into(), "5".into(), "6".into()], vec!["1".into(), "2".into(), "3".into()]));
    // All automatic numbers: in schematic order again.
    go(&mut prj, &Run::default());
    assert_eq!((numbers(&prj, &ids[0]), numbers(&prj, &ids[1])), (vec!["1".into(), "2".into(), "3".into()], vec!["4".into(), "5".into(), "6".into()]));
}

#[test]
fn a_run_counts_from_its_own_start_and_keeps_the_numbers_set_by_hand() {
    let (mut prj, ids) = project(1, 4);
    set_by_hand(&mut prj, ids[0][1], "110");
    let run = Run { start: Some(100), step: Some(10), ..Default::default() };
    go(&mut prj, &run);
    assert_eq!(numbers(&prj, &ids[0]), ["100", "110", "120", "130"]);
    assert_eq!(prj.wire_numbering.start, WireNumbering::default().start, "the settings of the project stay");
    go(&mut prj, &Run { overwrite: Overwrite::All, ..Default::default() });
    assert_eq!(numbers(&prj, &ids[0]), ["1", "2", "3", "4"]);
}

#[test]
fn released_pages_keep_their_numbers() {
    let (mut prj, ids) = project(2, 2);
    go(&mut prj, &Run::default());
    prj.pages[0].locked = true;
    prj.wire_numbering.prefix = "W".into();
    go(&mut prj, &Run { keep_released: true, overwrite: Overwrite::All, ..Default::default() });
    assert_eq!((numbers(&prj, &ids[0]), numbers(&prj, &ids[1])), (vec!["1".into(), "2".into()], vec!["W1".into(), "W2".into()]));
    let open = Netlist::build(&prj, false);
    assert_eq!(remove(&mut prj, &open, None, Remove::All).len(), 2);
    assert_eq!((numbers(&prj, &ids[0]), numbers(&prj, &ids[1])), (vec!["1".into(), "2".into()], vec![String::new(), String::new()]));
}

#[test]
fn numbers_are_removed_by_kind_and_scope() {
    let (mut prj, ids) = project(1, 3);
    set_by_hand(&mut prj, ids[0][0], "A");
    go(&mut prj, &Run::default());
    let open = Netlist::build(&prj, false);
    let one = HashSet::from([ids[0][1]]);
    let gone = remove(&mut prj, &open, Some(&one), Remove::All);
    assert_eq!(gone.iter().map(|c| (c.old.as_str(), c.new.as_str())).collect::<Vec<_>>(), [("1", "")]);
    assert_eq!(numbers(&prj, &ids[0]), ["A", "", "2"]);
    remove(&mut prj, &open, None, Remove::Manual);
    assert_eq!(numbers(&prj, &ids[0]), ["", "", "2"]);
    set_by_hand(&mut prj, ids[0][0], "B");
    remove(&mut prj, &open, None, Remove::Automatic);
    assert_eq!(numbers(&prj, &ids[0]), ["B", "", ""]);
}

#[test]
fn a_filled_connection_takes_the_number_on_the_other_side_of_a_feed_through_terminal() {
    let (mut prj, ids) = project(1, 1);
    // A second wire on the outer side of the right terminal, to a third one.
    let right = prj.pages[0].symbols[1].clone();
    let d = prj.symbol(&right.sym).unwrap();
    let outer = (0..d.pins.len()).map(|k| d.pin_world(k, right.pos, right.rot, right.mirror)).max_by(|a, b| a.x.total_cmp(&b.x)).unwrap();
    let dx = 80.0;
    let third = prj.new_id();
    prj.pages[0].symbols.push(SymbolInst { id: third, tag: "-X2".into(), pos: p(right.pos.x + dx, right.pos.y), ..right.clone() });
    let near = (0..d.pins.len()).map(|k| d.pin_world(k, p(right.pos.x + dx, right.pos.y), right.rot, right.mirror)).min_by(|a, b| a.x.total_cmp(&b.x)).unwrap();
    let id = prj.new_id();
    prj.pages[0].wires.push(Wire { id, a: outer, b: near, ..Default::default() });
    go(&mut prj, &Run { wires: Some(HashSet::from([ids[0][0]])), start: Some(7), ..Default::default() });
    assert_eq!(numbers(&prj, &[ids[0][0], id]), ["7", ""], "two connections");
    prj.strips.insert("-X1".into(), StripData { same_number: true, ..Default::default() });
    go(&mut prj, &Run { overwrite: Overwrite::None, ..Default::default() });
    assert_eq!(numbers(&prj, &[ids[0][0], id]), ["7", "7"]);
}
