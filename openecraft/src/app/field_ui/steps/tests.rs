use super::*;
// uses of the module
use openecraft_core::field::{Accessory, Bond, Node, Outline, Place, Segment};

fn plugins() -> Plugins {
    Plugins::new(Vec::<String>::new())
}

/// The demo with a plant layout: +CAB1 – tray T1 – junction J1 – free run F1 – motor -M1, an outline, a bond and an
/// accessory of -W1. Returns the ids of the three nodes, the two segments and the outline.
fn plant() -> (Session, [u64; 6]) {
    let mut prj = openecraft_core::sample::demo_project();
    let ids: Vec<u64> = (0..6).map(|_| prj.new_id()).collect();
    let (bond, accessory) = (prj.new_id(), prj.new_id());
    let node = |id, name: &str, x, z| Node { id, name: name.into(), x, y: 0.0, z };
    prj.field.nodes = vec![node(ids[0], "CAB", 0.0, 0.0), node(ids[1], "J1", 20.0, 0.0), node(ids[2], "M", 20.0, 3.0)];
    prj.field.segments = vec![
        Segment { id: ids[3], name: "T1".into(), a: ids[0], b: ids[1], width: 200.0, height: 60.0, ..Default::default() },
        Segment { id: ids[4], name: "F1".into(), a: ids[1], b: ids[2], kind: SegmentKind::Free, ..Default::default() },
    ];
    prj.field.places = vec![Place { tag: "+CAB1".into(), node: ids[0], drop: 0.0 }, Place { tag: "-M1".into(), node: ids[2], drop: 1.0 }];
    prj.field.outlines = vec![Outline { id: ids[5], name: "+M1".into(), points: vec![[0.0, 0.0], [5.0, 0.0], [5.0, 5.0]], conductive: true }];
    prj.field.bonds = vec![Bond { id: bond, a: "MET".into(), b: "+M1".into(), cross_section: "6".into(), ..Default::default() }];
    prj.field.accessories = vec![Accessory { id: accessory, cable: "-W1".into(), count: 2, ..Default::default() }];
    (Session::new(prj, None), [ids[0], ids[1], ids[2], ids[3], ids[4], ids[5]])
}

fn project(session: &Session) -> Project {
    Project::clone(&session.prj)
}

/// Runs `step`, checks that it wrote one undo step that takes the project back exactly, and redoes it.
fn one_step(session: &mut Session, step: Step) -> Done {
    let (before, rev) = (project(session), session.history.rev);
    let done = field_step(session, &plugins(), step.clone()).unwrap_or_else(|e| panic!("{step:?}: {e}"));
    let after = project(session);
    assert_ne!(after, before, "{step:?} changed the project");
    assert_eq!(session.history.rev, rev + 1, "{step:?} is one undo step");
    session.undo();
    assert_eq!(project(session), before, "{step:?}");
    session.redo();
    assert_eq!(project(session), after, "{step:?}");
    done
}

/// Checks that `step` fails and leaves the project and its history as they were.
fn refused(session: &mut Session, plugins: &Plugins, step: Step) -> String {
    let (before, rev) = (project(session), session.history.rev);
    let error = field_step(session, plugins, step.clone()).expect_err(&format!("{step:?} is refused"));
    assert_eq!(project(session), before, "{step:?}");
    assert_eq!((session.history.rev, session.has_open_ops()), (rev, false), "{step:?}");
    error
}

#[test]
fn drawing_on_the_plan_is_one_step_each_and_gives_the_ids() {
    let (mut session, [cab, j1, m, ..]) = plant();
    let Done::Added(a) = one_step(&mut session, Step::AddNode(1.3, -2.0)) else { panic!("the id of the node") };
    let Done::Added(b) = one_step(&mut session, Step::AddNode(4.0, 4.5)) else { panic!("the id of the node") };
    assert_ne!(a, b);
    let node = session.prj.field.node(a).unwrap();
    assert_eq!((node.x, node.y, node.z, node.name.as_str()), (1.3, -2.0, 0.0, ""));
    let Done::Added(s) = one_step(&mut session, Step::AddSegment(a, b, SegmentKind::Ladder)) else { panic!("the id of the segment") };
    let segment = session.prj.field.segment(s).unwrap();
    assert_eq!((segment.a, segment.b, segment.kind), (a, b, SegmentKind::Ladder));
    let corners = vec![[0.0, 0.0], [3.5, 0.0], [3.5, 2.0]];
    let Done::Added(o) = one_step(&mut session, Step::AddOutline(corners.clone())) else { panic!("the id of the outline") };
    let outline = session.prj.field.outlines.iter().find(|x| x.id == o).unwrap();
    assert_eq!((outline.name.as_str(), outline.points.clone(), outline.conductive), ("+M2", corners, true));
    one_step(&mut session, Step::Place(j1, "+CAB2".into()));
    assert!(session.prj.field.places.iter().any(|p| p.tag == "+CAB2" && p.node == j1 && p.drop == 0.0));
    // A tag placed again moves to the node.
    one_step(&mut session, Step::Place(m, "+CAB2".into()));
    assert_eq!(session.prj.field.places.iter().filter(|p| p.tag == "+CAB2").map(|p| p.node).collect::<Vec<_>>(), [m]);
    // Removing a node takes its segments and places along.
    one_step(&mut session, Step::RemoveNode(cab));
    assert!(session.prj.field.node(cab).is_none() && session.prj.field.segments.iter().all(|s| s.a != cab && s.b != cab));
    assert!(session.prj.field.places.iter().all(|p| p.node != cab));
}

#[test]
fn the_rows_of_the_tables_are_removed_one_step_each() {
    let (mut session, [.., t1, f1, outline]) = plant();
    let bond = session.prj.field.bonds[0].id;
    let accessory = session.prj.field.accessories[0].id;
    one_step(&mut session, Step::RemoveSegment(1, f1));
    one_step(&mut session, Step::RemoveSegment(0, t1));
    one_step(&mut session, Step::RemovePlace(1, "-M1".into()));
    one_step(&mut session, Step::RemoveOutline(0, outline));
    one_step(&mut session, Step::RemoveBond(0, bond));
    one_step(&mut session, Step::RemoveAccessory(0, accessory));
}

#[test]
fn bonds_accessories_routes_and_lengths_are_one_step_each() {
    let (mut session, [cab, j1, _, t1, ..]) = plant();
    let Done::Added(bond) = one_step(&mut session, Step::AddBond) else { panic!("the id of the bond") };
    let b = session.prj.field.bonds.iter().find(|b| b.id == bond).unwrap();
    assert_eq!((b.a.as_str(), b.kind, b.cross_section.as_str()), ("MET", BondKind::Main, "6"));
    assert_ne!(b.b, "MET");
    let Done::Added(accessory) = one_step(&mut session, Step::AddAccessory("-W1".into())) else { panic!("the id of the accessory") };
    let a = session.prj.field.accessories.iter().find(|a| a.id == accessory).unwrap();
    assert_eq!((a.cable.as_str(), a.count, a.kind, a.at.as_str()), ("-W1", 1, AccessoryKind::Gland, ""));
    one_step(&mut session, Step::Route("-W1".into(), vec![j1], vec![]));
    one_step(&mut session, Step::Route("-W1".into(), vec![j1, cab], vec![t1]));
    assert_eq!((session.prj.field.routes[0].via.clone(), session.prj.field.routes[0].avoid.clone()), (vec![j1, cab], vec![t1]));
    one_step(&mut session, Step::Route("-W1".into(), vec![], vec![]));
    assert!(session.prj.field.routes.is_empty());
    let Done::Count(n) = one_step(&mut session, Step::TakeLengths) else { panic!("the count") };
    assert_eq!(n, 1);
    // Nothing left to take over: no step.
    let rev = session.history.rev;
    assert_eq!(field_step(&mut session, &plugins(), Step::TakeLengths), Ok(Done::Count(0)));
    assert_eq!(session.history.rev, rev);
}

#[test]
fn a_refused_step_changes_nothing_and_records_no_step() {
    let (mut session, [cab, j1, _, t1, f1, outline]) = plant();
    let bond = session.prj.field.bonds[0].id;
    let accessory = session.prj.field.accessories[0].id;
    let p = plugins();
    // The plugin refuses these.
    refused(&mut session, &p, Step::AddSegment(j1, j1, SegmentKind::Tray));
    refused(&mut session, &p, Step::AddSegment(j1, 999_999, SegmentKind::Tray));
    refused(&mut session, &p, Step::AddOutline(vec![[0.0, 0.0], [1.0, 1.0]]));
    refused(&mut session, &p, Step::Place(999_999, "-X1".into()));
    refused(&mut session, &p, Step::RemoveNode(999_999));
    refused(&mut session, &p, Step::AddAccessory("-W99".into()));
    // The list was another one when the row was drawn.
    refused(&mut session, &p, Step::RemoveSegment(0, f1));
    refused(&mut session, &p, Step::RemoveSegment(7, t1));
    refused(&mut session, &p, Step::RemovePlace(0, "-M1".into()));
    refused(&mut session, &p, Step::RemoveOutline(1, outline));
    refused(&mut session, &p, Step::RemoveBond(0, bond + 1));
    refused(&mut session, &p, Step::RemoveAccessory(1, accessory));
    refused(&mut session, &p, Step::Route("-W99".into(), vec![cab], vec![]));
}

#[test]
fn the_plugin_switched_off_refuses_what_runs_its_commands_and_nothing_else() {
    let (mut session, [cab, j1, _, t1, _, outline]) = plant();
    let mut p = plugins();
    assert!(commands_on(&p));
    p.set_enabled("field", false);
    assert!(!commands_on(&p));
    for step in [
        Step::AddNode(1.0, 1.0),
        Step::AddSegment(cab, j1, SegmentKind::Tray),
        Step::AddOutline(vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]]),
        Step::Place(cab, "+X".into()),
        Step::RemoveNode(cab),
        Step::RemoveSegment(0, t1),
        Step::AddAccessory("-W1".into()),
        Step::TakeLengths,
    ] {
        assert_eq!(refused(&mut session, &p, step), plugin_off());
    }
    // The steps of the pane do not need it.
    let rev = session.history.rev;
    field_step(&mut session, &p, Step::AddBond).unwrap();
    field_step(&mut session, &p, Step::RemoveOutline(0, outline)).unwrap();
    assert_eq!(session.history.rev, rev + 2);
}

#[test]
fn a_node_is_never_named_by_the_text_of_another() {
    let (session, [cab, j1, m, _, f1, _]) = plant();
    let mut prj = project(&session);
    // A node before J1 named like the id of J1: the text N<id> still names J1.
    let first = prj.new_id();
    prj.field.nodes.insert(0, Node { id: first, name: j1.to_string(), ..Default::default() });
    let mut one = Session::new(prj.clone(), None);
    one_step(&mut one, Step::RemoveNode(j1));
    assert!(one.prj.field.node(first).is_some() && one.prj.field.node(j1).is_none());
    // Both texts of M are taken by nodes before it.
    let (second, third) = (prj.new_id(), prj.new_id());
    prj.field.nodes.insert(0, Node { id: second, name: format!("N{m}"), ..Default::default() });
    prj.field.nodes.insert(0, Node { id: third, name: m.to_string(), ..Default::default() });
    let mut both = Session::new(prj, None);
    refused(&mut both, &plugins(), Step::RemoveNode(m));
    refused(&mut both, &plugins(), Step::AddSegment(cab, m, SegmentKind::Tray));
    refused(&mut both, &plugins(), Step::Place(m, "-X1".into()));
    // The same for the segments: T1 is named like the id of F1, which is named itself.
    let mut prj = project(&session);
    prj.field.segments[0].name = f1.to_string();
    let mut named = Session::new(prj.clone(), None);
    refused(&mut named, &plugins(), Step::RemoveSegment(1, f1));
    prj.field.segments[1].name.clear();
    let mut unnamed = Session::new(prj, None);
    one_step(&mut unnamed, Step::RemoveSegment(1, f1));
    assert_eq!(unnamed.prj.field.segments.len(), 1);
}

#[test]
fn rows_that_share_an_id_are_told_apart_by_their_row() {
    let (session, [.., outline]) = plant();
    let mut prj = project(&session);
    let again = prj.field.outlines[0].clone();
    prj.field.outlines.push(Outline { name: "+M2".into(), ..again });
    let mut session = Session::new(prj, None);
    one_step(&mut session, Step::RemoveOutline(1, outline));
    assert_eq!(session.prj.field.outlines.iter().map(|o| o.name.as_str()).collect::<Vec<_>>(), ["+M1"]);
}

#[test]
fn typing_and_dragging_are_one_step_when_they_end() {
    let (mut session, [cab, ..]) = plant();
    let (before, rev) = (project(&session), session.history.rev);
    // A drag moves the node frame after frame, the name is typed in meanwhile.
    for (x, name) in [(0.5, "C"), (1.5, "CA"), (2.5, "CAB2")] {
        let mut field = session.prj.field.clone();
        let n = field.nodes.iter_mut().find(|n| n.id == cab).unwrap();
        (n.x, n.name) = (x, name.into());
        open_field(&mut session, field).unwrap();
    }
    assert_eq!((session.history.rev, session.has_open_ops()), (rev, true));
    // The same frame again writes nothing more.
    let same = session.prj.field.clone();
    open_field(&mut session, same).unwrap();
    session.commit(true);
    assert_eq!(session.history.rev, rev + 1);
    let node = session.prj.field.node(cab).unwrap();
    assert_eq!((node.x, node.name.as_str()), (2.5, "CAB2"));
    session.undo();
    assert_eq!(project(&session), before);
    session.redo();
    assert_eq!(session.prj.field.node(cab).unwrap().name, "CAB2");
}

#[test]
fn a_number_typed_that_is_no_number_does_not_break_undo() {
    let (mut session, [cab, ..]) = plant();
    let (before, rev) = (project(&session), session.history.rev);
    let mut field = session.prj.field.clone();
    field.nodes.iter_mut().find(|n| n.id == cab).unwrap().x = f32::NAN;
    open_field(&mut session, field.clone()).unwrap();
    // Drawn again with the value in the project: no new write.
    open_field(&mut session, field).unwrap();
    session.commit(true);
    assert_eq!(session.history.rev, rev + 1);
    assert!(session.prj.field.node(cab).unwrap().x.is_nan());
    // Another frame of the pane with it is no edit.
    let writes = session.prj.writes();
    let same = session.prj.field.clone();
    open_field(&mut session, same).unwrap();
    assert_eq!((session.prj.writes(), session.has_open_ops()), (writes, false));
    session.undo();
    assert_eq!(project(&session), before);
    session.redo();
    assert!(session.prj.field.node(cab).unwrap().x.is_nan());
    session.undo();
    assert_eq!(project(&session), before);
}

#[test]
fn what_is_typed_before_a_click_is_a_step_of_its_own() {
    let (mut session, [cab, ..]) = plant();
    let rev = session.history.rev;
    let mut field = session.prj.field.clone();
    field.rules.reserve = 2.0;
    open_field(&mut session, field).unwrap();
    field_step(&mut session, &plugins(), Step::AddNode(1.0, 1.0)).unwrap();
    assert_eq!(session.history.rev, rev + 2);
    session.undo();
    assert_eq!(session.prj.field.rules.reserve, 2.0);
    assert_eq!(session.prj.field.nodes.len(), 3);
    session.undo();
    assert_eq!(session.prj.field.rules.reserve, 0.5);
    assert!(session.prj.field.node(cab).is_some());
}
