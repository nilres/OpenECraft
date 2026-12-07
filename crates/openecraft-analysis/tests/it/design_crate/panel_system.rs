#![allow(unused_imports)]
use openecraft_core::panel::system::*;
// uses of the module
use openecraft_core::panel::EnclosureExt;
use openecraft_core::panel::{Enclosure, Face, ItemKind, PLATE_THICKNESS};
use openecraft_core::climate::Material;
use openecraft_core::parts::mechanics::{self, SystemData};
use openecraft_core::parts::vec3::V3;
use openecraft_i18n::tr;
use openecraft_core::model::panel::Build;
use openecraft_core::panel::{layout_material, new_enclosure};
use openecraft_core::sample::demo_project;

fn baying() -> Enclosure {
    let mut e = Enclosure::default();
    apply_system(&mut e, "baying", Some((800.0, 2000.0, 600.0)));
    e
}

#[test]
fn monobloc_enclosure_is_one_part() {
    let mut e = Enclosure::default();
    apply_system(&mut e, "compact", Some((600.0, 760.0, 210.0)));
    assert_eq!(e.part, "GEN.CE-600X760X210");
    let parts: Vec<_> = components(&e).into_iter().filter(|c| !c.part.is_empty()).collect();
    assert_eq!(parts.len(), 1);
    assert_eq!(parts[0].role, Role::Body);
    // Walls, door, plate still have their geometry.
    assert!(components(&e).iter().any(|c| c.role == Role::Wall(Face::Left) && !c.boxes.is_empty()));
    assert_eq!(e.wall(), 1.5);
}

#[test]
fn baying_system_components() {
    let mut e = baying();
    assert_eq!(e.build.plinth, 100.0);
    let cs = components(&e);
    let part = |r: Role| cs.iter().find(|c| c.role == r).map(|c| c.part.clone());
    assert_eq!(part(Role::Body).as_deref(), Some("GEN.TS-800X2000X600"));
    assert_eq!(part(Role::Wall(Face::Left)).as_deref(), Some("GEN.TS-SP-2000X600"));
    assert_eq!(part(Role::Wall(Face::Rear)).as_deref(), Some("GEN.TS-RW-800X2000"));
    assert_eq!(part(Role::Plinth).as_deref(), Some("GEN.PL-800X600-100"));
    // Frame: four posts and eight rails; plinth below the enclosure.
    assert_eq!(cs.iter().find(|c| c.role == Role::Body).unwrap().boxes.len(), 12);
    let plinth = cs.iter().find(|c| c.role == Role::Plinth).unwrap();
    assert!(plinth.boxes.iter().all(|b| b.0[1] >= e.height && b.1[1] <= e.height + 100.0));
    // Bayed to the right: no right side panel, one baying kit.
    e.build.right_open = true;
    let cs = components(&e);
    assert!(!cs.iter().any(|c| c.role == Role::Wall(Face::Right)));
    assert_eq!(cs.iter().find(|c| c.role == Role::BayingKit).map(|c| c.count), Some(1));
    // Every component part of the standard sizes is in the catalog.
    for c in cs.iter().filter(|c| !c.part.is_empty()) {
        assert!(openecraft_core::parts::catalog().iter().any(|p| p.number == c.part), "{}", c.part);
    }
}

#[test]
fn system_from_catalog_part() {
    let mut prj = demo_project();
    let e = new_enclosure(&mut prj, "GEN.TS-600X2000X500", "+CAB9");
    assert_eq!(e.build.system, "baying");
    assert_eq!((e.width, e.height, e.depth), (600.0, 2000.0, 500.0));
    assert_eq!(e.climate.material, Material::SheetSteel);
    let p = new_enclosure(&mut prj, "GEN.PC-300X400X180", "+B1");
    assert_eq!(p.climate.material, Material::Plastic);
    assert!(!p.build.left_open && p.build.plinth == 0.0);
}

#[test]
fn components_in_the_bill_of_materials() {
    let mut prj = demo_project();
    let mut e = baying();
    e.name = "+CAB2".into();
    e.build.gland_plate = true;
    e.build.left_open = true;
    prj.layout.enclosures.push(e);
    let bom = layout_material(&prj);
    let qty = |n: &str| bom.iter().find(|m| m.0 == n).map(|m| m.1);
    assert_eq!(qty("GEN.TS-800X2000X600"), Some(1.0));
    assert_eq!(qty("GEN.TS-SP-2000X600"), Some(1.0));
    assert_eq!(qty("GEN.GP-800X600"), Some(1.0));
    assert_eq!(qty(openecraft_core::parts::mechanics::BAYING_KIT), Some(1.0));
    // The plain enclosure of the demo keeps its part.
    assert_eq!(qty(openecraft_core::panel::ENCLOSURE_PART), Some(1.0));
}

#[test]
fn resizing_follows_the_part_number() {
    let mut e = baying();
    e.width = 1200.0;
    sync_part(&mut e);
    assert_eq!(e.part, "GEN.TS-1200X2000X600");
    apply_system(&mut e, "", None);
    assert!(e.system().is_none());
    // A plain enclosure of the catalog becomes the system's body.
    let mut plain = Enclosure { part: openecraft_core::panel::ENCLOSURE_PART.into(), width: 600.0, height: 600.0, depth: 350.0, ..Default::default() };
    apply_system(&mut plain, "compact", None);
    assert_eq!(plain.part, "GEN.CE-600X600X350");
}

#[test]
fn a_makers_enclosure_keeps_its_part() {
    let mut prj = openecraft_core::model::Project::default();
    let mut part = openecraft_core::parts::Part { number: "RIT.1360000".into(), width: 600.0, height: 600.0, depth: 350.0, ..Default::default() };
    part.tech_data = "Enclosure system: compact".into();
    prj.parts.push(part);
    let mut e = new_enclosure(&mut prj, "RIT.1360000", "+A1");
    assert_eq!((e.part.as_str(), e.build.system.as_str()), ("RIT.1360000", "compact"));
    e.width = 800.0;
    sync_part(&mut e);
    assert_eq!(e.part, "RIT.1360000");
}

#[test]
fn a_plinth_delivered_with_the_enclosure_is_no_part_of_its_own() {
    let mut prj = openecraft_core::model::Project::default();
    let db = openecraft_core::parts::PartsDb { parts: openecraft_core::parts::bundled::default_parts() };
    openecraft_core::parts::ensure_in_project(&mut prj, &db, "HAG.FR25S2");
    let e = new_enclosure(&mut prj, "HAG.FR25S2", "+HV");
    assert_eq!((e.part.as_str(), e.width, e.height, e.depth), ("HAG.FR25S2", 1300.0, 1850.0, 275.0));
    assert!(e.build.plinth_included && e.build.plinth == 200.0);
    let cs = components(&e);
    let plinth = cs.iter().find(|c| c.role == Role::Plinth).unwrap();
    assert!(plinth.part.is_empty() && !plinth.boxes.is_empty());
    // A plinth set by hand stays a part of its own.
    let mut plain = new_enclosure(&mut prj, "GEN.ENC-600X800", "+CAB1");
    plain.build.plinth = 100.0;
    assert_eq!(components(&plain).iter().find(|c| c.role == Role::Plinth).unwrap().part, "GEN.PL-600X250-100");
}

/// A maker's enclosure part with a model of 600 × 600 × 350 mm: its left wall, the door
/// leaf in front and the mounting plate inside.
fn maker_project() -> openecraft_core::model::Project {
    use openecraft_core::parts::vec3::box_triangles;
    let mut prj = openecraft_core::model::Project::default();
    let mut part = openecraft_core::parts::Part { number: "RIT.1360000".into(), width: 600.0, height: 600.0, depth: 350.0, ..Default::default() };
    part.tech_data = "Enclosure system: compact".into();
    let mut mesh = openecraft_core::parts::Mesh3d::default();
    for tri in [box_triangles([0.0, 0.0, 0.0], [1.5, 600.0, 345.0]), box_triangles([2.0, 2.0, 334.0], [598.0, 598.0, 350.0]), box_triangles([25.0, 12.5, 17.5], [575.0, 587.5, 20.0])].concat() {
        let base = mesh.vertices.len() as u32;
        mesh.vertices.extend(tri);
        mesh.triangles.push([base, base + 1, base + 2]);
    }
    part.model_3d = Some(mesh.into());
    prj.parts.push(part);
    prj
}

#[test]
fn the_makers_model_goes_with_walls_door_and_inside() {
    let mut prj = maker_project();
    let e = new_enclosure(&mut prj, "RIT.1360000", "+A1");
    let model = maker_model(&prj, &e).unwrap();
    let count = |f: Option<Face>| model.iter().filter(|(g, _)| *g == f).count();
    // The wall's front edge lies in the front that opens with the door.
    assert_eq!((count(Some(Face::Left)), count(Some(Face::Door)), count(None)), (10, 14, 12));
    // The body is the maker's part, also in the bill of materials.
    assert_eq!(components(&e).iter().find(|c| c.role == Role::Body).map(|c| c.part.as_str()), Some("RIT.1360000"));
    // Not for catalog enclosures or a model of another size.
    let mut other = e.clone();
    other.width = 800.0;
    assert!(maker_model(&prj, &other).is_none());
    assert!(maker_model(&prj, &baying()).is_none());
}

#[test]
fn a_makers_model_with_fixing_lugs_is_placed_by_its_body() {
    // A wall-mounted enclosure of 600 × 1750 × 260 mm whose model is 1820 mm high: its
    // body (600 × 1750 × 250) with fixing lugs standing 35 mm out at the top and the
    // bottom of its rear.
    use openecraft_core::parts::vec3::box_triangles;
    let mut prj = openecraft_core::model::Project::default();
    let mut part = openecraft_core::parts::Part { number: "MAKER.WALL-1".into(), width: 600.0, height: 1750.0, depth: 260.0, ..Default::default() };
    part.tech_data = "Enclosure system: compact".into();
    let mut mesh = openecraft_core::parts::Mesh3d::default();
    let body = box_triangles([0.0, 35.0, 0.0], [600.0, 1785.0, 250.0]);
    let lugs = [0.0, 1785.0].iter().flat_map(|&y| [20.0, 540.0].map(|x| box_triangles([x, y, 0.0], [x + 40.0, y + 35.0, 3.0]))).flatten();
    for tri in body.into_iter().chain(lugs) {
        let base = mesh.vertices.len() as u32;
        mesh.vertices.extend(tri);
        mesh.triangles.push([base, base + 1, base + 2]);
    }
    part.model_3d = Some(mesh.into());
    prj.parts.push(part);
    let mut e = new_enclosure(&mut prj, "MAKER.WALL-1", "+CAB1");
    assert_eq!((e.width, e.height, e.depth), (600.0, 1750.0, 260.0));
    let model = maker_model(&prj, &e).expect("the maker's model");
    // Moved, not scaled: the body from 0 to the enclosure's height, the lugs beyond.
    let (low, high) = model.iter().flat_map(|(_, t)| t.iter().map(|v| v[1])).fold((f32::MAX, f32::MIN), |(l, h), y| (l.min(y), h.max(y)));
    assert_eq!((low, high), (-35.0, 1785.0));
    let count = |f: Option<Face>| model.iter().filter(|(g, _)| *g == f).count();
    assert_eq!((count(Some(Face::Bottom)), count(Some(Face::Roof)), count(Some(Face::Left)), count(Some(Face::Right))), (2, 2, 2, 2));
    assert_eq!(unused_model_size(&prj, &e), None);
    // A model whose body is another size stays unused.
    e.height = 1650.0;
    assert!(maker_model(&prj, &e).is_none());
    assert_eq!(unused_model_size(&prj, &e), Some([600.0, 1820.0, 250.0]));
    e.height = 1900.0;
    assert!(maker_model(&prj, &e).is_none());
    // Lugs of 15 mm, within the 2 % the model may differ: still placed by its body.
    let mut small = prj.parts[0].clone();
    small.number = "MAKER.WALL-2".into();
    let mut mesh = openecraft_core::parts::Mesh3d::default();
    let body = box_triangles([0.0, 15.0, 0.0], [600.0, 1765.0, 250.0]);
    let lugs = [0.0, 1765.0].iter().flat_map(|&y| [20.0, 540.0].map(|x| box_triangles([x, y, 0.0], [x + 40.0, y + 15.0, 3.0]))).flatten();
    for tri in body.into_iter().chain(lugs) {
        let base = mesh.vertices.len() as u32;
        mesh.vertices.extend(tri);
        mesh.triangles.push([base, base + 1, base + 2]);
    }
    small.model_3d = Some(mesh.into());
    prj.parts.push(small);
    let e = new_enclosure(&mut prj, "MAKER.WALL-2", "+CAB2");
    let model = maker_model(&prj, &e).expect("the maker's model");
    let (low, high) = model.iter().flat_map(|(_, t)| t.iter().map(|v| v[1])).fold((f32::MAX, f32::MIN), |(l, h), y| (l.min(y), h.max(y)));
    assert_eq!((low, high), (-15.0, 1765.0));
}

#[test]
fn a_makers_mounting_plate_is_no_wall_of_its_body() {
    // A model 20 mm deeper than its enclosure (600 × 1750 × 260 mm, within the 10 % of
    // the depth) with the rear wall at 0, the mounting plate at 18 and the door at 278.5:
    // the plate and the door are 260 mm apart, but the body starts at its rear wall.
    use openecraft_core::parts::vec3::box_triangles;
    let mut prj = openecraft_core::model::Project::default();
    let mut part = openecraft_core::parts::Part { number: "MAKER.PLATE".into(), width: 600.0, height: 1750.0, depth: 260.0, ..Default::default() };
    part.tech_data = "Enclosure system: compact".into();
    let mesh = |plate: f32, depth: f32| {
        let mut mesh = openecraft_core::parts::Mesh3d::default();
        let rear = box_triangles([0.0; 3], [600.0, 1750.0, 1.5]);
        let plate = box_triangles([25.0, 25.0, plate - 2.0], [575.0, 1725.0, plate]);
        let door = box_triangles([0.0, 0.0, depth - 1.5], [600.0, 1750.0, depth]);
        for tri in rear.into_iter().chain(plate).chain(door) {
            let base = mesh.vertices.len() as u32;
            mesh.vertices.extend(tri);
            mesh.triangles.push([base, base + 1, base + 2]);
        }
        mesh
    };
    part.model_3d = Some(mesh(20.0, 280.0).into());
    prj.parts.push(part);
    let mut e = new_enclosure(&mut prj, "MAKER.PLATE", "+CAB1");
    let model = maker_model(&prj, &e).expect("the maker's model");
    let (low, high) = model.iter().flat_map(|(_, t)| t.iter().map(|v| v[2])).fold((f32::MAX, f32::MIN), |(l, h), z| (l.min(z), h.max(z)));
    assert_eq!((low, high), (0.0, 280.0));
    assert!(model[12..24].iter().all(|(f, _)| f.is_none()), "the plate lies inside");
    assert!(model[..12].iter().any(|(f, _)| *f == Some(Face::Rear)));
    // A model 40 mm deeper whose plate front is 210 mm from the door stays unused.
    prj.parts[0].model_3d = Some(mesh(40.0, 250.0).into());
    e.depth = 210.0;
    assert!(maker_model(&prj, &e).is_none());
    assert_eq!(unused_model_size(&prj, &e), Some([600.0, 1750.0, 250.0]));
}

#[test]
fn a_painted_door_goes_with_the_door_only() {
    // The model marks its door: the wall's front edge stays with the wall.
    let mut prj = maker_project();
    let mut mesh = openecraft_core::parts::Mesh3d::clone(prj.parts[0].model_3d.as_ref().unwrap());
    mesh.colors = (0..mesh.triangles.len()).map(|i| if (12..24).contains(&i) { openecraft_core::parts::DOOR_PAINT } else { openecraft_core::parts::UNPAINTED }).collect();
    prj.parts[0].model_3d = Some(mesh.into());
    let e = new_enclosure(&mut prj, "RIT.1360000", "+A1");
    let model = maker_model(&prj, &e).unwrap();
    let count = |f: Option<Face>| model.iter().filter(|(g, _)| *g == f).count();
    assert_eq!((count(Some(Face::Left)), count(Some(Face::Door)), count(None)), (12, 12, 12));
}
