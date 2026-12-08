use super::*;

fn edited() -> Project {
    let mut p = Project::default();
    p.info.name = "Plant".into();
    p.wire_colors = true;
    p.next_id += 5;
    p
}

/// A project whose first page holds a frozen report table with runtime-only row targets.
fn with_targets() -> Project {
    let mut p = Project::default();
    let table = report_blocks::PageTable { targets: vec![Some((1, 2))], ..Default::default() };
    p.pages[0].report = Some(report_blocks::ReportPart { frozen: Some(table), ..Default::default() });
    p
}

#[test]
fn between_is_none_exactly_when_equal() {
    let a = Project::default();
    assert!(Patch::between(&a, &a.clone()).is_none());
    let patch = Patch::between(&a, &edited()).unwrap();
    let fields: Vec<&str> = patch.changes.iter().map(Change::field).collect();
    assert_eq!(fields, ["info", "wire_colors", "next_id"]);
}

#[test]
fn every_field_is_covered() {
    // One edit per field would be long; the macro destructures `Project` without `..`
    // (a new field does not compile), so this checks that put / is_in / current agree
    // on every field through the whole project at once.
    let a = Project::default();
    let b = edited();
    for c in Patch::between(&a, &b).unwrap().changes {
        let mut p = a.clone();
        assert!(c.before.is_in(&p), "{}", c.field());
        c.after.put(&mut p);
        assert!(c.after.is_in(&p) && c.after.current(&p) == *c.after, "{}", c.field());
    }
    // The two fields that never compare are not patched.
    let mut q = a.clone();
    q.id_floor = Default::default();
    assert!(Patch::between(&a, &q).is_none());
}

#[test]
fn patch_op_applies_and_inverts() {
    let a = Project::default();
    let b = edited();
    let op = Op::Rebase(Box::new(Patch::between(&a, &b).unwrap()));
    let mut p = a.clone();
    op.apply(&mut p).unwrap();
    assert_eq!(p, b);
    op.inverse().apply(&mut p).unwrap();
    assert_eq!(p, a);
}

#[test]
fn stale_op_is_refused() {
    let a = Project::default();
    let op = Op::Rebase(Box::new(Patch::between(&a, &edited()).unwrap()));
    let mut other = a.clone();
    other.next_id = 99;
    assert_eq!(op.apply(&mut other), Err(EngineError::Stale("next_id".into())));
}

#[test]
fn runtime_only_data_survives_apply_and_inverse() {
    let a = Project::default();
    let b = with_targets();
    let op = Op::Rebase(Box::new(Patch::between(&a, &b).unwrap()));
    let mut p = a.clone();
    op.apply(&mut p).unwrap();
    assert_eq!(p.pages[0].report.as_ref().unwrap().frozen.as_ref().unwrap().targets, [Some((1, 2))]);
    op.inverse().apply(&mut p).unwrap();
    assert_eq!(p, a);
    // And the other way round: the targets are put back by the undo.
    let op = Op::Rebase(Box::new(Patch::between(&b, &a).unwrap()));
    let mut p = b.clone();
    op.apply(&mut p).unwrap();
    op.inverse().apply(&mut p).unwrap();
    assert_eq!(p.pages[0].report.as_ref().unwrap().frozen.as_ref().unwrap().targets, [Some((1, 2))]);
}

#[test]
fn op_serde_round_trip() {
    let op = Op::Rebase(Box::new(Patch::between(&Project::default(), &edited()).unwrap()));
    let json = serde_json::to_string(&op).unwrap();
    assert_eq!(serde_json::from_str::<Op>(&json).unwrap(), op);
}

#[test]
fn cables_with_a_length_that_is_not_a_number_are_no_change() {
    let mut a = Project::default();
    a.cables.push(Cable { id: 1, tag: "-W1".into(), length: f32::NAN, ..Default::default() });
    let b = a.clone();
    assert!(Patch::between(&a, &b).is_none());
    assert!(changed_beside_objects(&a, &b).is_empty());
    assert!(crate::engine::diff(&a, &b).is_empty());
    // A real change of the cables is still one.
    let mut c = a.clone();
    c.cables[0].description = "Feed".into();
    assert_eq!(changed_beside_objects(&a, &c).iter().map(|c| c.field()).collect::<Vec<_>>(), ["cables"]);
}

#[test]
fn plot_frames_with_a_measure_that_is_not_a_number_are_no_change() {
    let mut a = Project::default();
    a.forms.frames.push(crate::frame::PlotFrame { name: "Odd".into(), margin: f32::NAN, ..Default::default() });
    let b = a.clone();
    assert!(Patch::between(&a, &b).is_none());
    assert!(changed_beside_objects(&a, &b).is_empty());
    assert!(crate::engine::diff(&a, &b).is_empty());
    assert!(FieldValue::forms(b.forms.clone()).is_in(&a));
    // A real change of the forms is still one.
    let mut c = a.clone();
    c.forms.frames[0].columns += 1;
    assert_eq!(changed_beside_objects(&a, &c).iter().map(|c| c.field()).collect::<Vec<_>>(), ["forms"]);
    assert!(!FieldValue::forms(c.forms.clone()).is_in(&a));
}

#[test]
fn a_placement_that_is_not_a_number_is_no_change_of_the_property_library() {
    use crate::model::props::Scheme;
    let mut a = Project::default();
    let entry = PlacedProp { key: "device.tag".into(), offset: crate::geom::p(f32::NAN, 0.0), ..Default::default() };
    a.property_db.schemes.push(Scheme { name: "Odd".into(), entries: vec![entry], ..Default::default() });
    let b = a.clone();
    assert!(Patch::between(&a, &b).is_none());
    assert!(changed_beside_objects(&a, &b).is_empty());
    assert!(crate::engine::diff(&a, &b).is_empty());
    assert!(FieldValue::property_db(b.property_db.clone()).is_in(&a));
    // A real change of the library is still one.
    let mut c = a.clone();
    c.property_db.schemes[0].description = "Odd one".into();
    assert_eq!(changed_beside_objects(&a, &c).iter().map(|c| c.field()).collect::<Vec<_>>(), ["property_db"]);
    assert!(!FieldValue::property_db(c.property_db.clone()).is_in(&a));
}

#[test]
fn a_placement_changing_between_infinity_and_not_a_number_is_a_change_of_the_property_library() {
    use crate::model::props::Scheme;
    let at = |x: f32| {
        let mut p = Project::default();
        let entry = PlacedProp { key: "device.tag".into(), offset: crate::geom::p(x, 0.0), ..Default::default() };
        p.property_db.schemes.push(Scheme { name: "Odd".into(), entries: vec![entry], ..Default::default() });
        p
    };
    let (inf, nan) = (at(f32::INFINITY), at(f32::NAN));
    assert!(!inf.property_db.same(&nan.property_db));
    assert!(!FieldValue::property_db(nan.property_db.clone()).is_in(&inf));
    assert_eq!(changed_beside_objects(&inf, &nan).iter().map(|c| c.field()).collect::<Vec<_>>(), ["property_db"]);
    assert!(nan.property_db.same(&nan.property_db.clone()));
}
