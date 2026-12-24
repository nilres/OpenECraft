use super::*;
use crate::model::panel::EnclosureKind;

fn crossing(id: u64, leaf: usize, y: f32, width: f32) -> DoorCrossing {
    DoorCrossing { id, name: format!("C{id}"), leaf, y, width, ..Default::default() }
}

fn said(e: &Enclosure) -> Vec<String> {
    let mut prj = Project::default();
    prj.layout.enclosures = vec![e.clone()];
    problems(&prj).iter().map(|i| i.message()).collect()
}

#[test]
fn a_crossing_beyond_its_leaf_or_over_another_one_is_reported() {
    let mut e = Enclosure { name: "+S1".into(), width: 800.0, height: 1000.0, ..Default::default() };
    assert!(doors::set(&mut e, "2"));
    // To the edges of the leaf, side by side, and at one height on two leaves.
    e.door_crossings = vec![crossing(1, 0, 25.0, 50.0), crossing(2, 0, 75.0, 50.0), crossing(3, 1, 25.0, 50.0), crossing(4, 1, 975.0, 50.0)];
    assert_eq!(said(&e), [""; 0]);
    e.door_crossings[1].y = 70.0;
    e.door_crossings[2].y = 20.0;
    e.door_crossings[3].y = 980.0;
    assert_eq!(said(&e), [
        "+S1: the door crossings C1 and C2 of door leaf 1 overlap",
        "+S1: the door crossing C3 reaches beyond door leaf 2",
        "+S1: the door crossing C4 reaches beyond door leaf 2",
    ]);
}

#[test]
fn a_crossing_of_a_door_leaf_that_is_gone_is_reported() {
    let mut e = Enclosure { name: "+S1".into(), door_crossings: vec![crossing(1, 0, 100.0, 50.0), crossing(2, 1, 100.0, 50.0)], ..Default::default() };
    assert!(doors::set(&mut e, "2"));
    assert_eq!(said(&e), [""; 0]);
    assert!(doors::set(&mut e, ""));
    assert_eq!(said(&e), ["+S1: the door crossing C2 is on door leaf 2, which does not exist"]);
    e.build.system = rack::RACK_SYSTEM.into();
    assert_eq!(said(&e).len(), 2, "a rack has no door");
    e = Enclosure { kind: EnclosureKind::Room, build: Default::default(), ..e };
    assert_eq!(said(&e).len(), 2, "neither has a room");
}
