#![allow(unused_imports)]
use openecraft_core::panel::separation::*;
// uses of the module
use openecraft_core::panel::EnclosureExt;
use openecraft_core::panel::{busbars, item_box, Enclosure, ItemKind, PanelItem};
use openecraft_core::issue::{Issue, Severity};
use openecraft_core::model::{PageKind, Project};
use openecraft_core::netlist::Netlist;
use openecraft_core::parts::vec3::V3;
use openecraft_core::symbols::Func;
use openecraft_i18n::tr_fmt;
use std::collections::{BTreeMap, BTreeSet};
use openecraft_core::model::panel::Separation;
use openecraft_core::panel::{add_plane, default_plane, Face, MountingPlane, PlaneKind};
use openecraft_core::sample::example;

/// A cabinet 600 x 800 x 250 (walls 2 mm, mounting plate at 20 mm).
fn cabinet() -> Project {
    let mut prj = Project::default();
    prj.layout.enclosures.push(Enclosure { id: 1, ..Default::default() });
    prj
}

/// A sheet of `kind` across the whole cabinet, parallel to `base`.
fn across(prj: &mut Project, kind: PlaneKind, base: Face) -> u64 {
    let pl = default_plane(&prj.layout.enclosures[0], kind, base);
    add_plane(prj, 0, pl).unwrap()
}

#[test]
fn the_forms_have_codes_titles_and_rules() {
    assert_eq!(Separation::parse("Form 2b"), Some(Separation::Form2b));
    assert_eq!(Separation::parse("form4a"), Some(Separation::Form4a));
    assert_eq!(Separation::parse("5"), None);
    assert_eq!(Separation::Form3b.title(), "Form 3b");
    assert!(!Separation::Form1.busbars_from_units());
    assert!(Separation::Form2a.busbars_from_units() && !Separation::Form2a.terminals_from_busbars());
    assert!(Separation::Form2b.terminals_from_busbars() && !Separation::Form2b.units_from_each_other());
    assert!(Separation::Form3a.units_from_each_other() && Separation::Form3a.terminals_from_units() && !Separation::Form3a.terminals_from_busbars());
    assert!(Separation::Form4b.terminals_from_each_other() && !Separation::Form3b.terminals_from_each_other());
    assert!(Separation::ALL.iter().all(|f| !f.description().is_empty()));
}

#[test]
fn a_cabinet_without_partitions_is_one_compartment() {
    let prj = cabinet();
    let c = compartments(&prj.layout.enclosures[0]);
    assert_eq!(c.count, 1);
    assert_eq!(c.at([300.0, 400.0, 100.0]), Some(0));
    assert_eq!(c.bounds(0), Some(([2.0, 2.0, 20.0], [598.0, 798.0, 248.0])));
    // A room has none.
    let room = Enclosure { kind: openecraft_core::panel::EnclosureKind::Room, ..Default::default() };
    assert_eq!(compartments(&room).count, 0);
}

#[test]
fn partitions_and_barriers_across_the_cabinet_divide_it() {
    let mut prj = cabinet();
    let shelf = across(&mut prj, PlaneKind::Partition, Face::Roof);
    let e = &prj.layout.enclosures[0];
    // The new partition reaches the walls, the mounting plate and the door.
    let (lo, hi) = openecraft_core::panel::sheet_box(e, openecraft_core::panel::plane(e, shelf).unwrap());
    assert_eq!(([lo[0], lo[2]], [hi[0], hi[2]]), ([2.0, 20.0], [598.0, 248.0]));
    let c = compartments(e);
    assert_eq!(c.count, 2);
    assert_eq!((c.at([300.0, 100.0, 100.0]), c.at([300.0, 700.0, 100.0])), (Some(0), Some(1)));
    // A point in the sheet is beside it; one outside the cabinet in the nearest one.
    assert!(c.at([300.0, (lo[1] + hi[1]) / 2.0, 100.0]).is_some());
    assert_eq!(c.at([300.0, -50.0, 400.0]), Some(0));
    // Below the shelf a barrier parallel to the left side: three.
    let wall = across(&mut prj, PlaneKind::Barrier, Face::Left);
    let e = &mut prj.layout.enclosures[0];
    let pl = e.planes.iter_mut().find(|p| p.id == wall).unwrap();
    // The side seen from the left: y downwards from the roof.
    (pl.y, pl.h) = (hi[1], 798.0 - hi[1]);
    let c = compartments(e);
    assert_eq!(c.count, 3);
    assert_ne!(c.at([100.0, 700.0, 100.0]), c.at([500.0, 700.0, 100.0]));
    // A plate on stand-offs divides nothing.
    e.planes.iter_mut().find(|p| p.id == wall).unwrap().kind = PlaneKind::Plate;
    assert_eq!(compartments(e).count, 2);
}

#[test]
fn a_gap_or_a_cutout_joins_the_compartments() {
    let mut prj = cabinet();
    let shelf = across(&mut prj, PlaneKind::Partition, Face::Roof);
    let e = &mut prj.layout.enclosures[0];
    e.planes[0].w -= 50.0;
    assert_eq!(compartments(e).count, 1);
    e.planes[0].w += 50.0;
    assert_eq!(compartments(e).count, 2);
    e.items.push(PanelItem { id: 9, kind: ItemKind::Cutout, x: 100.0, y: 50.0, w: 60.0, h: 60.0, face: Face::Plane(shelf, 0), ..Default::default() });
    assert_eq!(compartments(e).count, 1);
}

#[test]
fn the_front_view_shows_the_sheets_seen_edge_on() {
    let mut prj = cabinet();
    across(&mut prj, PlaneKind::Barrier, Face::Roof);
    let plate = MountingPlane { base: Face::Plate, x: 50.0, y: 100.0, w: 300.0, h: 400.0, distance: 50.0, thickness: 3.0, ..Default::default() };
    add_plane(&mut prj, 0, plate).unwrap();
    let e = &prj.layout.enclosures[0];
    // The barrier across the plate, not the plate in front of it.
    let seen = sheets_across(e, Face::Plate);
    assert_eq!(seen.len(), 1, "{seen:?}");
    let (lo, hi) = seen[0];
    assert!(hi[1] - lo[1] < 5.0 && hi[0] - lo[0] > 500.0, "{seen:?}");
    // From above it lies flat.
    assert!(sheets_across(e, Face::Roof).is_empty());
}

/// The example with the distribution cabinet built to form 2b, and its index.
fn distribution() -> (Project, usize) {
    let prj = example("industrial_main_distribution").unwrap();
    let ei = prj.layout.enclosures.iter().position(|e| e.name == "+HV2").unwrap();
    (prj, ei)
}

fn messages(prj: &Project) -> Vec<String> {
    problems(prj, &Netlist::build(prj, true)).iter().map(|i| i.message()).collect()
}

#[test]
fn the_functional_units_come_from_the_power_circuits() {
    let (prj, _) = distribution();
    let u = units(&prj, &Netlist::build(&prj, true));
    let of = |tag: &str| u.of(tag).map(|n| u.units[n].name.clone());
    // A switch and the fuse behind it are one unit; every strip one of its own.
    assert_eq!(of("=DIST+HV2-Q25"), of("=DIST+HV2-F25"));
    assert_ne!(of("=DIST+HV2-Q25"), of("=DIST+HV2-Q26"));
    assert_ne!(of("=DIST+HV2-Q21"), of("=DIST+HV2-Q22"));
    assert_eq!(of("=DIST+HV2-X25"), None);
    // The terminals of an outgoing feeder belong to its unit.
    let e = &prj.layout.enclosures.iter().find(|e| e.name == "+HV2").unwrap();
    let x25 = e.items.iter().find(|i| i.tag == "=DIST+HV2-X25").unwrap();
    assert_eq!(u.of_terminals(x25), [u.of("=DIST+HV2-F25").unwrap()].into());
}

#[test]
fn the_example_is_built_to_form_2b() {
    let (prj, ei) = distribution();
    let e = &prj.layout.enclosures[ei];
    assert_eq!(e.separation, Some(Separation::Form2b));
    assert_eq!(e.planes.iter().filter(|p| p.kind == PlaneKind::Barrier).count(), 3);
    let cmp = compartments(e);
    assert!(cmp.count >= 2, "{}", cmp.count);
    let at = |tag: &str| cmp.of_item(e, e.items.iter().find(|i| i.tag == tag).unwrap());
    let bars = cmp.of_item(e, e.items.iter().find(|i| i.kind == ItemKind::Busbar).unwrap());
    for outside in ["=DIST+HV2-F21", "=DIST+HV2-X21", "=DIST+HV2-F25", "=DIST+HV2-X26"] {
        assert_ne!(at(outside), bars, "{outside}");
    }
    assert!(messages(&prj).is_empty(), "{:?}", messages(&prj));
}

#[test]
fn the_check_finds_what_the_form_separates() {
    let (mut prj, ei) = distribution();
    // Form 3b: the voltage taps above, the strips in front of the bars and the
    // residual current devices below share the compartment outside the bars, the
    // terminals too; the strips reach into the bars without a problem.
    prj.layout.enclosures[ei].separation = Some(Separation::Form3b);
    let found = messages(&prj);
    assert!(found.iter().any(|m| m.contains("units of =DIST+HV2-F21 and =DIST+HV2-F22") && m.contains("form 3b")), "{found:?}");
    assert!(found.iter().any(|m| m.contains("units of =DIST+HV2-F21 and =DIST+HV2-Q25")), "{found:?}");
    assert!(found.iter().any(|m| m.contains("terminal =DIST+HV2-X25") && m.contains("with the functional unit")), "{found:?}");
    assert!(!found.iter().any(|m| m.contains("busbar system")), "{found:?}");
    // Form 4b: the terminals of the two feeders below too.
    prj.layout.enclosures[ei].separation = Some(Separation::Form4b);
    let found = messages(&prj);
    assert!(found.iter().any(|m| m.contains("the terminals") && m.contains("X25") && m.contains("X26")), "{found:?}");
    // Without the barrier above the bars the voltage taps and their terminals join them.
    prj.layout.enclosures[ei].separation = Some(Separation::Form2b);
    let e = &mut prj.layout.enclosures[ei];
    let top = e.planes.iter().position(|p| p.kind == PlaneKind::Barrier && p.base == Face::Roof).unwrap();
    e.planes.remove(top);
    let found = messages(&prj);
    assert!(found.iter().any(|m| m.contains("=DIST+HV2-F21 of a functional unit") && m.contains("busbar system")), "{found:?}");
    assert!(found.iter().any(|m| m.contains("terminal =DIST+HV2-X21") && m.contains("busbar system")), "{found:?}");
    // Not declared or form 1: nothing to check.
    prj.layout.enclosures[ei].separation = Some(Separation::Form1);
    assert!(messages(&prj).is_empty());
}

#[test]
fn a_device_on_the_bars_reaches_through_the_barriers() {
    let (prj, ei) = distribution();
    let e = &prj.layout.enclosures[ei];
    let mut found = Vec::new();
    openecraft_core::panel::planes::check(&prj, e, &mut |_, _, _, m: String| found.push(m));
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn only_cabinets_have_a_form() {
    let mut room = Enclosure { kind: openecraft_core::panel::EnclosureKind::Room, ..Default::default() };
    assert!(set_form(&mut room, Some(Separation::Form2a)).is_err());
    let mut prj = cabinet();
    set_form(&mut prj.layout.enclosures[0], Some(Separation::Form4a)).unwrap();
    assert_eq!(prj.layout.enclosures[0].separation, Some(Separation::Form4a));
}

