//! Distributed terminals (roadmap F08.9): one terminal drawn in pieces, each wired where it stands.

use openecraft_core::geom::p;
use openecraft_core::model::{Page, PageKind, Project, SymbolInst, Wire};
use openecraft_core::netlist::queries::NetQueries;
use openecraft_core::netlist::{connections, pin_designation, Netlist};
use openecraft_core::{ops, placement_ops, placements, strips};

fn add(prj: &mut Project, page: usize, sym: &str, tag: &str, label: &str, y: f32) -> u64 {
    let id = prj.new_id();
    let pins = prj.symbol(sym).unwrap().pins.iter().map(|x| x.label.to_string()).collect();
    prj.pages[page].symbols.push(SymbolInst { id, sym: sym.into(), tag: tag.into(), label: label.into(), pos: p(60.0, y), pins, ..Default::default() });
    id
}

/// A wire from the connection point `a` (symbol, pin) to `b` on `page`.
fn wire(prj: &mut Project, page: usize, a: (u64, usize), b: (u64, usize)) {
    let at = |(id, pin): (u64, usize)| {
        let s = prj.pages[page].symbols.iter().find(|s| s.id == id).unwrap();
        prj.symbol(&s.sym).unwrap().pin_world(pin, s.pos, s.rot, s.mirror)
    };
    let (a, b) = (at(a), at(b));
    let id = prj.new_id();
    prj.pages[page].wires.push(Wire { id, a, b, ..Default::default() });
}

/// -K1 above terminal -X1:1 on the first page, a piece of the terminal above -K2 on the second. The ids of the terminal and
/// its piece.
fn distributed() -> (Project, u64, u64) {
    let mut prj = Project::new_default();
    let id = prj.new_id();
    prj.pages.push(Page::new(id, "90", "Second", PageKind::Schematic));
    let second = prj.pages.len() - 1;
    let (k1, x1) = (add(&mut prj, 0, "coil", "-K1", "", 40.0), add(&mut prj, 0, "term", "-X1", "1", 100.0));
    wire(&mut prj, 0, (k1, 1), (x1, 0));
    let piece = placement_ops::place(&mut prj, x1, second, "term", p(60.0, 40.0), 0, false).unwrap().id;
    let k2 = add(&mut prj, second, "coil", "-K2", "", 100.0);
    wire(&mut prj, second, (piece, 1), (k2, 0));
    prj.sync_device_ids();
    (prj, x1, piece)
}

/// The wired pairs of connection points by their designations, each pair sorted.
fn pairs(prj: &Project) -> Vec<[String; 2]> {
    let (nl, open) = (Netlist::build(prj, true), Netlist::build(prj, false));
    let mut out: Vec<[String; 2]> = connections(prj, &nl, &open)
        .iter()
        .map(|c| {
            let mut ends = [pin_designation(prj, c.a), pin_designation(prj, c.b)];
            ends.sort();
            ends
        })
        .collect();
    out.sort();
    out
}

#[test]
fn a_piece_carries_the_potential_and_the_strip_has_one_terminal() {
    let (prj, x1, piece) = distributed();
    let net = |nl: &Netlist, id: u64, pin: usize| nl.pin_net[&(id, pin)];
    let (nl, open) = (Netlist::build(&prj, true), Netlist::build(&prj, false));
    let far = prj.pages.last().unwrap().symbols.iter().find(|s| s.tag == "-K2").unwrap().id;
    assert_eq!((net(&nl, x1, 0), net(&nl, x1, 0)), (net(&nl, piece, 1), net(&nl, far, 0)));
    // With the sides apart each stands for itself.
    assert_ne!(net(&open, x1, 1), net(&open, piece, 1));
    assert_eq!(strips::terminals(&prj, "-X1").iter().map(|t| t.id).collect::<Vec<_>>(), [x1]);
    let rows = strips::rows(&prj, "-X1", &nl, &open);
    assert_eq!(rows.iter().map(|r| (r.label.as_str(), r.external.as_str(), r.internal.as_str())).collect::<Vec<_>>(), [("1", "-K1:A2", "-K2:A1")]);
    // Two wires, none between the pages.
    assert_eq!(pairs(&prj), [["-K1:A2", "-X1:1"], ["-K2:A1", "-X1:1"]]);
    assert!(!nl.unconnected.iter().any(|(_, id, pin)| [(far, 0), (piece, 1), (x1, 0)].contains(&(*id, *pin))));
}

#[test]
fn a_piece_follows_its_terminal_and_takes_its_place() {
    let (mut prj, x1, piece) = distributed();
    let find = |prj: &Project, id: u64| prj.pages.iter().flat_map(|p| &p.symbols).find(|s| s.id == id).cloned();
    let sym = prj.pages[0].symbols.iter().position(|s| s.id == x1).unwrap();
    prj.pages[0].symbols[sym].label = "7".into();
    assert_eq!(pairs(&prj), [["-K1:A2", "-X1:7"], ["-K2:A1", "-X1:7"]]);
    let before = prj.clone();
    ops::rename_device(&mut prj, "-X1", "-X5");
    let follow = placements::changes(&prj, &before);
    follow.apply(&mut prj, &before);
    assert_eq!(find(&prj, piece).unwrap().tag, "-X5");
    // The terminal deleted: the piece is the terminal then, with its designation.
    let before = prj.clone();
    prj.pages[0].symbols.retain(|s| s.id != x1);
    placements::changes(&prj, &before).apply(&mut prj, &before);
    let left = find(&prj, piece).unwrap();
    assert_eq!((left.function, left.piece, left.label.as_str()), (0, false, "7"));
    assert_eq!(strips::terminals(&prj, "-X5").len(), 1);
}

#[test]
fn a_piece_needs_a_terminal_symbol_on_a_schematic_page() {
    let (mut prj, x1, piece) = distributed();
    // A piece of a piece is one of the terminal.
    let third = placement_ops::place(&mut prj, piece, 0, "term", p(120.0, 60.0), 0, false).unwrap().id;
    let s = prj.pages[0].symbols.iter().find(|s| s.id == third).unwrap();
    assert!(s.function == x1 && s.is_piece());
    assert!(placement_ops::place(&mut prj, x1, 0, "coil", p(160.0, 60.0), 0, false).is_err());
}

/// The nets of the editor, kept from edit to edit, are those built anew.
#[test]
fn the_kept_nets_follow_the_edits_of_a_piece() {
    let (mut prj, x1, piece) = distributed();
    let mut q = NetQueries::default();
    let mut same = |prj: &Project, what: &str| {
        q.sync(prj);
        let (nl, open) = q.netlists(prj);
        let (a, b) = (Netlist::build(prj, true), Netlist::build(prj, false));
        assert!(*nl == a && *open == b, "{what}: nets");
        assert!(*q.connections(prj, &nl, &open) == connections(prj, &a, &b), "{what}: connections");
    };
    same(&prj, "as made");
    let at = |prj: &Project, id: u64| prj.pages.iter().enumerate().find_map(|(i, p)| p.symbols.iter().position(|s| s.id == id).map(|k| (i, k))).unwrap();
    let (page, k) = at(&prj, x1);
    prj.pages[page].symbols[k].label = "4".into();
    same(&prj, "another designation");
    let (page, k) = at(&prj, piece);
    prj.pages[page].symbols[k].pos = p(200.0, 200.0);
    same(&prj, "the piece moved off its wire");
    prj.pages[page].symbols.remove(k);
    same(&prj, "the piece removed");
}
