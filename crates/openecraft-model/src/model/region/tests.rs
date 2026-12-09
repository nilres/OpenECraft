use super::*;
use crate::geom::p;
use crate::model::Project;
use crate::properties::{self, Object, Origin};
use crate::structure::{self, Aspect};

fn square(x: f32, y: f32, size: f32) -> Vec<P> {
    vec![p(x, y), p(x + size, y), p(x + size, y + size), p(x, y + size)]
}

fn region(id: u64, poly: Vec<P>, location: &str) -> Region {
    Region { id, polygon: poly, assigns: Dt { location: location.into(), ..Default::default() }, ..Default::default() }
}

#[test]
fn a_point_is_inside_an_outline_of_any_shape_edges_included() {
    // An L: the notch at the top right is outside.
    let l = vec![p(0.0, 0.0), p(10.0, 0.0), p(10.0, 5.0), p(5.0, 5.0), p(5.0, 10.0), p(0.0, 10.0)];
    assert!(contains(&l, p(2.0, 8.0)));
    assert!(!contains(&l, p(8.0, 8.0)));
    assert!(contains(&l, p(10.0, 2.0)));
    assert!(contains(&l, p(5.0, 7.0)));
    assert!(!contains(&l, p(11.0, 2.0)));
    assert_eq!(area(&l), 75.0);
}

#[test]
fn outlines_that_are_no_region_are_refused() {
    assert!(check_polygon(&square(0.0, 0.0, 10.0)).is_ok());
    assert!(check_polygon(&[p(0.0, 0.0), p(1.0, 1.0)]).is_err());
    assert!(check_polygon(&[p(0.0, 0.0), p(5.0, 5.0), p(10.0, 10.0)]).is_err());
    assert!(check_polygon(&[p(0.0, 0.0), p(10.0, 10.0), p(10.0, 0.0), p(0.0, 10.0)]).is_err());
    assert!(check_polygon(&[p(0.0, 0.0), p(f32::NAN, 1.0), p(1.0, 0.0)]).is_err());
}

#[test]
fn the_regions_at_a_point_are_listed_innermost_first_and_nesting_is_geometry() {
    let mut pg = Project::default().pages.remove(0);
    pg.regions = vec![region(2, square(20.0, 20.0, 20.0), "INNER"), region(1, square(0.0, 0.0, 100.0), "OUTER")];
    let ids = |q: P| pg.regions_at(q).iter().map(|r| r.id).collect::<Vec<_>>();
    assert_eq!(ids(p(30.0, 30.0)), [2, 1]);
    assert_eq!(ids(p(60.0, 60.0)), [1]);
    assert!(ids(p(200.0, 0.0)).is_empty());
    assert!(pg.regions[1].encloses(&pg.regions[0].polygon));
    assert!(!pg.regions[1].overlaps_without_nesting(&pg.regions[0]));
    assert!(region(3, square(90.0, 90.0, 20.0), "").overlaps_without_nesting(&pg.regions[1]));
}

#[test]
fn a_symbol_inside_a_region_takes_its_structure_and_outside_the_pages() {
    let mut pg = Project::default().pages.remove(0);
    pg.function = "SYS".into();
    pg.location = "CAB1".into();
    pg.regions.push(region(1, vec![p(0.0, 0.0), p(100.0, 0.0), p(0.0, 100.0)], "FIELD"));
    assert_eq!(structure::scope(&pg, p(10.0, 10.0)).structure(), "=SYS+FIELD");
    assert_eq!(structure::scope(&pg, p(90.0, 90.0)).structure(), "=SYS+CAB1");
    assert_eq!(structure::given_at(&pg, p(10.0, 10.0), Aspect::Location), Some("FIELD"));
    assert_eq!(structure::given_at(&pg, p(10.0, 10.0), Aspect::Function), None);
}

#[test]
fn a_property_that_opts_in_takes_the_value_of_the_innermost_region_that_has_one() {
    let mut prj = Project::default();
    properties::define(&mut prj, crate::model::properties::PropDef { key: "user.zone".into(), name: "Zone".into(), class: crate::model::properties::ObjectClass::Function, inherit_from_region: true, ..Default::default() }).unwrap();
    properties::define(&mut prj, crate::model::properties::PropDef { key: "user.plain".into(), name: "Plain".into(), class: crate::model::properties::ObjectClass::Function, ..Default::default() }).unwrap();
    let id = prj.new_id();
    prj.pages[0].symbols.push(crate::model::SymbolInst { id, sym: "coil".into(), pos: p(30.0, 30.0), ..Default::default() });
    let mut outer = region(10, square(0.0, 0.0, 100.0), "");
    outer.values.insert("user.zone".into(), "Z1".into());
    outer.values.insert("user.plain".into(), "P".into());
    // The inner region has no value: the outer one gives it.
    prj.pages[0].regions = vec![outer, region(11, square(20.0, 20.0, 20.0), "")];
    let obj = Object::Function(id);
    assert_eq!(properties::get_origin(&prj, &obj, "user.zone"), ("Z1".to_string(), Origin::Region));
    assert_eq!(properties::get(&prj, &obj, "user.plain"), "");
    prj.pages[0].regions[1].values.insert("user.zone".into(), "Z2".into());
    assert_eq!(properties::get(&prj, &obj, "user.zone"), "Z2");
    // Its own value wins; moved out, nothing is inherited.
    properties::set(&mut prj, &obj, "user.zone", "OWN").unwrap();
    assert_eq!(properties::get(&prj, &obj, "user.zone"), "OWN");
    properties::set(&mut prj, &obj, "user.zone", "").unwrap();
    prj.pages[0].symbols[0].pos = p(500.0, 500.0);
    assert_eq!(properties::get(&prj, &obj, "user.zone"), "");
}

#[test]
fn a_project_saved_without_regions_loads_and_saves_without_them() {
    let prj = Project::default();
    let text = prj.to_json();
    assert!(!text.contains("\"regions\""));
    let back = Project::from_json(&text).unwrap();
    assert!(back.pages.iter().all(|pg| pg.regions.is_empty()));
}

#[test]
fn a_region_round_trips_with_its_identifiers_in_the_store_form() {
    let mut prj = Project::default();
    prj.structures.define(Aspect::Location, "FIELD", "Field");
    prj.pages[0].regions.push(Region { id: 5, name: "Field".into(), kind: "mounting_panel".into(), values: [("user.zone".to_string(), "Z1".to_string())].into(), ..region(5, square(0.0, 0.0, 50.0), "FIELD") });
    prj.sync_structure_ids();
    let back = Project::from_json(&prj.to_json()).unwrap();
    assert_eq!(back.pages[0].regions, prj.pages[0].regions);
    // A rename of the identifier reaches the region.
    let mut renamed = back.clone();
    let row = renamed.structures.segments.iter().find(|s| s.identifier == "FIELD").unwrap().id;
    renamed.rename_level(row, "FIELD", "YARD").unwrap();
    assert_eq!(renamed.pages[0].regions[0].assigns.location, "YARD");
}
