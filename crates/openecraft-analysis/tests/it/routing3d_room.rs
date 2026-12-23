use openecraft_core::routing3d::room::*;
use openecraft_core::analysis::Analysis;
use openecraft_core::geom::p;
use openecraft_core::model::routing3d::RouteKind;
use openecraft_core::panel::{SitePlace, ENCLOSURE_PART};
use openecraft_core::parts::FnKind;
use openecraft_core::routing3d::{freeze, FrozenRoute, RoutedItem, Status};
use openecraft_core::testkit::Kit;

use openecraft_core::model::Project;
use openecraft_core::panel::{self, Face};
use openecraft_core::parts::vec3::{add, manhattan, sub, V3};

/// Room +ROOM1 (4 x 3 m, 2.8 m high) with the cabinet +CAB1 (600 x 800 x 250) against
/// its rear wall at x 500. Ball valve -QM1 in the cabinet, -QM2 and -QM3 on the right
/// wall; hoses -QM1:2 – -QM2:1 and -QM2:2 – -QM3:1. Returns the project, the room and
/// the cabinet.
pub(crate) fn pump_room() -> (Project, usize, usize) {
    let mut k = Kit::new();
    let q1 = k.sym("fl_shutoff", 100.0, 40.0, "-QM1", "");
    let q2 = k.sym("fl_shutoff", 100.0, 80.0, "-QM2", "");
    let q3 = k.sym("fl_shutoff", 100.0, 120.0, "-QM3", "");
    k.wire((q1, "2"), (q2, "1"));
    k.wire((q2, "2"), (q3, "1"));
    k.part("-QM1", FnKind::FluidComponent, "1 2", |p| (p.width, p.height, p.depth) = (40.0, 60.0, 50.0));
    for tag in ["-QM2", "-QM3"] {
        k.part(tag, FnKind::FluidComponent, "1 2", |p| {
            (p.width, p.height, p.depth) = (160.0, 120.0, 140.0);
            p.mounting_data.wall_mount = true;
        });
    }
    let mut prj = k.prj;
    let room = panel::new_room(&mut prj, "+ROOM1", 4000.0, 3000.0, 2800.0);
    prj.layout.enclosures.push(room);
    let cab = panel::new_enclosure(&mut prj, ENCLOSURE_PART, "+CAB1");
    prj.layout.enclosures.push(cab);
    let (r, c) = (0, 1);
    panel::set_room(&mut prj, c, Some(r), Some(SitePlace { x: 500.0, z: 0.0, angle: 0.0 })).unwrap();
    panel::place_device_on(&mut prj, c, "-QM1", p(250.0, 300.0), Face::Plate).unwrap();
    panel::mount_on_wall(&mut prj, r, "-QM2", Face::Wall(1), p(1000.0, 1200.0)).unwrap();
    panel::mount_on_wall(&mut prj, r, "-QM3", Face::Wall(1), p(2400.0, 1200.0)).unwrap();
    (prj, r, c)
}

fn with_roof_gland(prj: &mut Project, c: usize) -> u64 {
    panel::place_accessory(prj, c, "GEN.GLAND-M25", Face::Roof, p(282.0, 107.0)).unwrap()
}

fn tube<'a>(an: &'a Analysis, tag: &str) -> &'a RoutedItem {
    an.routing.items.iter().find(|i| i.kind == RouteKind::Tube && i.key.contains(tag)).unwrap_or_else(|| panic!("hose at {tag}"))
}

fn grid_length(points: &[V3]) -> f32 {
    openecraft_core::routing3d::grid::length(points)
}

#[test]
fn a_hose_from_a_cabinet_to_the_wall_runs_through_its_gland() {
    let (mut prj, r, c) = pump_room();
    let an = openecraft_analysis::checked_analysis(&prj);
    let h = tube(&an, "-QM1");
    assert!(h.routed(), "{:?}", h.status);
    // Without a gland through the middle of the roof, and reported.
    assert_eq!(h.legs.len(), 2);
    assert!(an.issues.iter().any(|i| i.message().contains("enters through the roof")), "{:?}", an.issues);
    let gland = with_roof_gland(&mut prj, c);
    let an = openecraft_analysis::checked_analysis(&prj);
    assert!(!an.issues.iter().any(|i| i.message().contains("enters through the roof")));
    let h = tube(&an, "-QM1");
    assert!(h.routed(), "{:?}", h.status);
    assert_eq!(h.legs.iter().map(|l| l.enclosure).collect::<Vec<_>>(), vec![c, r]);
    assert_eq!(h.enclosures, vec![c, r]);
    assert_eq!(h.points.len(), h.legs.iter().map(|l| l.points.len()).sum::<usize>());
    // The cabinet leg ends at the gland, the room leg starts above the roof.
    let pos = panel::positions(&prj.layout);
    let poses = panel::site_poses(&prj);
    let cab = &prj.layout.enclosures[c];
    let g = cab.item(gland).unwrap();
    let inside = add(panel::face_point(cab, Face::Roof, [g.x + g.w / 2.0, g.y + g.h / 2.0, 5.0]), pos[c]);
    assert!(manhattan(*h.legs[0].points.last().unwrap(), inside) < 1.0);
    let start = sub(h.legs[1].points[0], pos[r]);
    assert!(start[1] < 2800.0 - 800.0, "above the cabinet: {start:?}");
    let outside = panel::face_point(cab, Face::Roof, [g.x + g.w / 2.0, g.y + g.h / 2.0, -openecraft_core::routing3d::room::OUTSIDE]);
    assert!(manhattan(start, cabinet_in_room(&prj, &poses, r, c, outside)) < 1.0);
    // The length is that of both legs (less the rounded bends) and the allowances.
    let legs: f32 = h.legs.iter().map(|l| grid_length(&l.points)).sum();
    let extra = 2.0 * prj.fluid.allowance;
    assert!(h.length <= legs + extra + 0.5 && h.length > 0.9 * legs, "{} {}", h.length, legs);
    // The hose between the two wall valves stays in the room.
    let h2 = tube(&an, "-QM3");
    assert!(h2.routed() && h2.legs.is_empty());
    assert_eq!(h2.enclosures, vec![r]);
}

#[test]
fn frozen_routes_through_the_room_keep_their_legs() {
    let (mut prj, r, c) = pump_room();
    with_roof_gland(&mut prj, c);
    let an = openecraft_analysis::checked_analysis(&prj);
    let key = tube(&an, "-QM1").key.clone();
    assert_eq!(freeze(&mut prj, &an.routing, std::slice::from_ref(&key)), 1);
    let f = prj.layout.frozen.iter().find(|f| f.key == key).unwrap();
    assert_eq!(f.legs.len(), 2);
    assert!(f.points.is_empty());
    assert_eq!((f.legs[0].enclosure, f.legs[1].enclosure), (prj.layout.enclosures[c].id, prj.layout.enclosures[r].id));
    let json = serde_json::to_string(&prj.layout.frozen).unwrap();
    assert_eq!(serde_json::from_str::<Vec<FrozenRoute>>(&json).unwrap(), prj.layout.frozen);
    let an = openecraft_analysis::checked_analysis(&prj);
    let h = tube(&an, "-QM1");
    assert_eq!(h.status, Status::Frozen);
    assert!(an.routing.changes.is_empty(), "{:?}", an.routing.changes);
    // The cabinet moves along the wall: its gland with it, the frozen route no longer fits.
    panel::set_room(&mut prj, c, Some(r), Some(SitePlace { x: 1500.0, z: 0.0, angle: 0.0 })).unwrap();
    let an = openecraft_analysis::checked_analysis(&prj);
    assert_eq!(tube(&an, "-QM1").status, Status::Rerouted);
    assert!(an.issues.iter().any(|i| i.message().contains("Frozen route of")));
}
