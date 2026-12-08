use super::*;
// uses of the module
use openecraft_core::field::{Accessory, Bond, Node, Outline, Place, Segment};
use openecraft_core::model::Project;

/// An app with the demo and a plant layout: +CAB1 – tray T1 – motor -M1, an outline, a bond and an accessory of -W1;
/// the node of the cabinet and the cable -W1 are selected.
fn app_with_plant() -> (App, egui::Context, [u64; 2]) {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    let mut prj = openecraft_core::sample::demo_project();
    let (cab, m, segment, outline, bond, accessory) = (prj.new_id(), prj.new_id(), prj.new_id(), prj.new_id(), prj.new_id(), prj.new_id());
    prj.field.nodes = vec![Node { id: cab, name: "CAB".into(), ..Default::default() }, Node { id: m, x: 20.0, z: 3.0, ..Default::default() }];
    prj.field.segments = vec![Segment { id: segment, a: cab, b: m, width: 200.0, height: 60.0, ..Default::default() }];
    prj.field.places = vec![Place { tag: "+CAB1".into(), node: cab, drop: 0.0 }, Place { tag: "-M1".into(), node: m, drop: 1.0 }];
    prj.field.outlines = vec![Outline { id: outline, name: "+M1".into(), points: vec![[0.0, 0.0], [5.0, 0.0], [5.0, 5.0]], conductive: true }];
    prj.field.bonds = vec![Bond { id: bond, a: "MET".into(), b: "+M1".into(), cross_section: "6".into(), ..Default::default() }];
    prj.field.accessories = vec![Accessory { id: accessory, cable: "-W1".into(), count: 2, ..Default::default() }];
    app.replace_project(prj, None);
    app.session.analysis_now(&app.plugins);
    app.field_ui.node = Some(cab);
    app.field_ui.outline_sel = Some(outline);
    app.field_ui.cable = Some("-W1".into());
    (app, ctx, [cab, m])
}

fn frame(app: &mut App, ctx: &egui::Context) {
    ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200., 900.))), ..Default::default() }, |ui| app.field_pane(ui)).drop_without_applying_deltas();
    app.session.commit(true);
}

fn project(app: &App) -> Project {
    Project::clone(&app.session.prj)
}

#[test]
fn drawing_every_tab_twice_writes_nothing() {
    for plugin_on in [true, false] {
        let (mut app, ctx, _) = app_with_plant();
        app.plugins.set_enabled("field", plugin_on);
        let (before, rev) = (project(&app), app.session.history.rev);
        for tab in [Tab::Plant, Tab::Network, Tab::Cables, Tab::Bonding, Tab::Accessories, Tab::Rules] {
            app.field_ui.tab = tab;
            for _ in 0..2 {
                frame(&mut app, &ctx);
            }
        }
        assert_eq!(app.session.history.rev, rev, "plugin on: {plugin_on}");
        assert!(!app.session.has_open_ops());
        assert_eq!(project(&app), before);
    }
}

#[test]
fn a_step_that_fails_leaves_the_pane_as_it_was() {
    let (mut app, ctx, [cab, _]) = app_with_plant();
    let missing = 999_999;
    let outline = vec![[0.0, 0.0], [1.0, 0.0]];
    app.field_ui.outline = outline.clone();
    app.field_ui.tag = "+X".into();
    app.field_ui.node = Some(missing);
    app.field_ui.start = Some(cab);
    let (before, rev) = (project(&app), app.session.history.rev);
    let field = app.session.prj.field.clone();
    app.write_field(&ctx, field, vec![Step::AddOutline(outline.clone()), Step::Place(missing, "+X".into()), Step::AddSegment(cab, missing, SegmentKind::Tray), Step::RemoveNode(missing)]);
    assert_eq!((app.field_ui.outline.clone(), app.field_ui.tag.as_str(), app.field_ui.node, app.field_ui.start), (outline, "+X", Some(missing), Some(cab)));
    assert_eq!((project(&app), app.session.history.rev), (before, rev));
}

#[test]
fn a_step_that_is_done_updates_the_pane() {
    let (mut app, ctx, [cab, m]) = app_with_plant();
    app.field_ui.outline = vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]];
    app.field_ui.tag = "+X".into();
    app.field_ui.start = Some(cab);
    let field = app.session.prj.field.clone();
    app.write_field(&ctx, field, vec![Step::AddOutline(app.field_ui.outline.clone()), Step::Place(cab, "+X".into()), Step::AddSegment(cab, m, SegmentKind::Ladder), Step::AddNode(2.0, 3.0)]);
    assert!(app.field_ui.outline.is_empty() && app.field_ui.tag.is_empty());
    assert_eq!(app.field_ui.start, Some(m));
    let node = app.session.prj.field.nodes.last().unwrap();
    assert_eq!((node.x, node.y), (2.0, 3.0));
    assert_eq!(app.field_ui.node, Some(node.id));
    let rev = app.session.history.rev;
    let field = app.session.prj.field.clone();
    app.write_field(&ctx, field, vec![Step::RemoveNode(node.id)]);
    assert_eq!((app.field_ui.node, app.session.history.rev), (None, rev + 1));
}

#[test]
fn settling_follows_each_step_that_was_done() {
    let mut fu = FieldUi { outline: vec![[0.0, 0.0], [1.0, 0.0]], tag: "+X".into(), node: Some(3), start: Some(4), ..Default::default() };
    // Nothing is settled for a step that failed (the pane calls `settle` after success only); the successes:
    settle(&mut fu, &Step::AddNode(1.0, 1.0), &Done::Added(9));
    assert_eq!(fu.node, Some(9));
    settle(&mut fu, &Step::AddSegment(4, 5, SegmentKind::Tray), &Done::Added(10));
    assert_eq!(fu.start, Some(5));
    settle(&mut fu, &Step::Place(9, "+X".into()), &Done::Nothing);
    assert!(fu.tag.is_empty());
    settle(&mut fu, &Step::AddOutline(vec![]), &Done::Added(11));
    assert!(fu.outline.is_empty());
    settle(&mut fu, &Step::RemoveNode(2), &Done::Nothing);
    assert_eq!(fu.node, Some(9));
    settle(&mut fu, &Step::RemoveNode(9), &Done::Nothing);
    assert_eq!(fu.node, None);
}
