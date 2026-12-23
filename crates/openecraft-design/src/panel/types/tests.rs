use super::*;
use crate::model::panel::MountingPlane;

#[test]
fn every_kind_of_item_and_plane_has_one_row() {
    // Exhaustive: a new kind does not compile until it is listed here.
    let kinds = [Device, Rail, Duct, Busbar, Cutout, Accessory, MountingPlate];
    for kind in kinds {
        match kind {
            Device | Rail | Duct | Busbar | Cutout | Accessory | MountingPlate => {}
        }
        assert_eq!(ITEM_TYPES.iter().filter(|t| t.kind == kind).count(), 1, "{kind:?}");
        assert_eq!(item_type(kind).kind, kind);
    }
    assert_eq!(ITEM_TYPES.len(), kinds.len());
    for kind in [PlaneKind::Plate, PlaneKind::Partition, PlaneKind::SwingFrame, PlaneKind::Barrier] {
        match kind {
            PlaneKind::Plate | PlaneKind::Partition | PlaneKind::SwingFrame | PlaneKind::Barrier => {}
        }
        assert_eq!(PLANE_TYPES.iter().filter(|t| t.kind == kind).count(), 1, "{kind:?}");
    }
    // What carries something has points for it, and the other way round.
    assert!(ITEM_TYPES.iter().all(|t| t.receivers.is_empty() == t.carries.is_empty()));
}

#[test]
fn a_rail_takes_clips_and_a_surface_takes_backs_and_holes() {
    use PointKind::{Hole, Surface};
    assert!(PointKind::Rail.fits(PointKind::Rail));
    for a in [Surface, Hole] {
        assert!(!a.fits(PointKind::Rail) && !PointKind::Rail.fits(a));
        assert!(a.fits(Surface) && a.fits(Hole));
    }
}

#[test]
fn the_surfaces_of_an_enclosure_are_its_faces_and_the_fronts_on_them_without_barriers() {
    let plane = |id, kind| MountingPlane { id, kind, w: 300.0, h: 300.0, distance: 80.0, ..Default::default() };
    let item = |id, kind, face| PanelItem { id, kind, face, ..Default::default() };
    let e = Enclosure {
        planes: vec![plane(1, PlaneKind::Partition), plane(2, PlaneKind::Barrier)],
        items: vec![item(5, Device, Face::Plate), item(6, Rail, Face::Plate), item(7, Duct, Face::Plate), item(8, MountingPlate, Face::Plate), item(9, Accessory, Face::Door)],
        ..Default::default()
    };
    let faces = mounting_faces(&e);
    assert!(faces.contains(&Face::Plate) && faces.contains(&Face::Plane(1, 0)) && faces.contains(&Face::Plane(1, 1)));
    assert!(!faces.iter().any(|f| matches!(f, Face::Plane(2, _))));
    let on = |face| auto_planes(&e, face).map(|a| match a { AutoPlane::Face(_) => 0, AutoPlane::Front(i) => i.id }).collect::<Vec<_>>();
    assert_eq!(on(Face::Plate), [0, 5, 8]);
    assert_eq!(on(Face::Door), [0, 9]);
    assert_eq!(on(Face::Plane(1, 1)), [0]);
    assert!(on(Face::Plane(2, 0)).is_empty());
}
