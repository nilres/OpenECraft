use super::*;

fn red_wires() -> RevisionStyle {
    let mut added = Rule { mark: Mark { marker: Some(true), ..Mark::default() }, ..Rule::default() };
    added.objects.insert(Object::Wire, Mark { color: Some([255, 0, 0]), cloud: Some(true), ..Mark::default() });
    RevisionStyle { name: "Red wires".into(), rules: [(Change::Added, added)].into(), deleted: Deleted::Outline, page_marker: PageMarker::Margin, ..RevisionStyle::default() }
}

#[test]
fn the_builtin_style_puts_the_marker_at_every_change_and_nothing_else() {
    let style = RevisionStyle::builtin();
    for change in Change::ALL {
        for object in Object::ALL {
            assert_eq!(style.mark(change, object), Mark { marker: Some(true), ..Mark::default() }, "{change:?} {object:?}");
        }
    }
    assert_eq!((style.deleted, style.page_marker), (Deleted::Hidden, PageMarker::None));
    assert!(style.name.is_empty());
}

#[test]
fn the_mark_of_a_kind_of_object_takes_what_it_leaves_out_from_its_rule() {
    let style = red_wires();
    assert_eq!(style.mark(Change::Added, Object::Wire), Mark { color: Some([255, 0, 0]), cloud: Some(true), marker: Some(true), ..Mark::default() });
    assert_eq!(style.mark(Change::Added, Object::Symbol), Mark { marker: Some(true), ..Mark::default() });
    assert_eq!(style.mark(Change::Changed, Object::Wire), Mark::default(), "no rule: not marked");
    assert_eq!(style.mark(Change::Moved, Object::Wire), Mark::default(), "no rule for moves: not marked");
}

#[test]
fn a_moved_object_is_marked_by_the_rule_of_its_own_kind() {
    let mut style = RevisionStyle::builtin();
    style.rules.get_mut(&Change::Moved).unwrap().mark.color = Some([0, 0, 255]);
    assert_eq!(style.mark(Change::Moved, Object::Symbol).color, Some([0, 0, 255]));
    assert_eq!(style.mark(Change::Changed, Object::Symbol).color, None);
}

#[test]
fn a_style_reads_back_as_it_was_written_and_keeps_fields_it_does_not_know() {
    let style = red_wires();
    let json = serde_json::to_value(&style).unwrap();
    assert_eq!(json["rules"]["added"]["objects"]["wire"]["color"], serde_json::json!([255, 0, 0]));
    assert_eq!(json["deleted"], "outline");
    assert_eq!(serde_json::from_value::<RevisionStyle>(json).unwrap(), style);
    let newer = serde_json::json!({ "name": "Newer", "rules": { "added": { "mark": { "hatch": "dots" }, "later": 1 } }, "fade": true });
    let read: RevisionStyle = serde_json::from_value(newer.clone()).unwrap();
    assert_eq!(serde_json::to_value(&read).unwrap(), newer);
}

#[test]
fn the_project_uses_the_style_it_chooses_by_id_and_the_builtin_one_otherwise() {
    let mut prj = Project::default();
    assert_eq!(*prj.revision_style(), RevisionStyle::builtin());
    let was = prj.clone();
    prj.revision_marking.styles.push(red_wires());
    prj.sync_library_ids(&was);
    let id = prj.library_id(KIND, "Red wires");
    assert!(prj.choose_revision_style("not an id").is_err());
    assert!(prj.revision_marking.style.is_empty());
    prj.choose_revision_style(&id).unwrap();
    assert_eq!(prj.revision_marking.style, id);
    assert_eq!(*prj.revision_style(), red_wires());
    // A rename keeps the ID, so the choice.
    let was = prj.clone();
    prj.revision_marking.styles[0].name = "Red".into();
    prj.sync_library_ids(&was);
    assert_eq!(prj.revision_style().name, "Red");
    // A style the project no longer has: the built-in one.
    prj.revision_marking.styles.clear();
    assert_eq!(*prj.revision_style(), RevisionStyle::builtin());
    prj.choose_revision_style("").unwrap();
    assert!(prj.revision_marking.is_default());
}
