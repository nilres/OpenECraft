use super::super::tests::{click, frame, ready};
use super::*;
use egui::{Event, Key, Modifiers};

fn shape(id: u64, kind: ShapeKind, a: P, b: P) -> Shape {
    Shape { id, kind, a, b, ..Default::default() }
}

fn page(shapes: Vec<Shape>) -> Project {
    let mut prj = Project::default();
    *prj.pages[0].graphics_mut().shapes_mut() = shapes;
    prj.fix_next_id();
    prj
}

fn shapes(prj: &Project) -> &[Shape] {
    prj.pages[0].graphics().shapes()
}

fn editor(prj: &mut Project, tool: Trim) -> (Editor, egui::Context) {
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, prj);
    ed.set_tool(Tool::Trim(tool));
    (ed, ctx)
}

fn type_in(ed: &mut Editor, ctx: &egui::Context, prj: &mut Project, text: &str) {
    frame(ed, ctx, prj, 0, vec![Event::Text(text.into())]);
    let enter = Event::Key { key: Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE };
    frame(ed, ctx, prj, 0, vec![enter]);
    frame(ed, ctx, prj, 0, Vec::new());
}

#[test]
fn a_click_cuts_the_section_off() {
    let mut prj = page(vec![shape(1, ShapeKind::Line, p(40.0, 100.0), p(140.0, 100.0)), shape(2, ShapeKind::Line, p(100.0, 80.0), p(100.0, 120.0))]);
    let (mut ed, ctx) = editor(&mut prj, Trim::CutOff);
    click(&mut ed, &ctx, &mut prj, 0, p(121.0, 100.0));
    assert_eq!((shapes(&prj).len(), shapes(&prj)[0].b), (2, p(100.0, 100.0)));
    click(&mut ed, &ctx, &mut prj, 0, p(200.0, 200.0));
    assert_eq!(shapes(&prj).len(), 2, "nothing there");
    assert_eq!(ed.tool, Tool::Trim(Trim::CutOff), "the tool stays");
}

#[test]
fn a_locked_layer_is_not_trimmed() {
    let mut prj = page(vec![Shape { layer: "Held".into(), ..shape(1, ShapeKind::Line, p(40.0, 100.0), p(140.0, 100.0)) }]);
    prj.layers.push(graphics::Layer { locked: true, ..graphics::Layer::new("Held") });
    let (mut ed, ctx) = editor(&mut prj, Trim::CutOff);
    click(&mut ed, &ctx, &mut prj, 0, p(121.0, 100.0));
    assert_eq!(shapes(&prj).len(), 1);
}

#[test]
fn an_end_goes_to_a_click_a_crossing_or_a_typed_length() {
    let mut prj = page(vec![shape(1, ShapeKind::Line, p(40.0, 100.0), p(80.0, 100.0)), shape(2, ShapeKind::Line, p(130.5, 60.0), p(130.5, 140.0))]);
    let (mut ed, ctx) = editor(&mut prj, Trim::Length);
    click(&mut ed, &ctx, &mut prj, 0, p(76.0, 100.0));
    assert!(ed.busy());
    click(&mut ed, &ctx, &mut prj, 0, p(100.0, 112.0));
    assert_eq!((shapes(&prj)[0].a, shapes(&prj)[0].b), (p(40.0, 100.0), p(100.0, 100.0)));
    click(&mut ed, &ctx, &mut prj, 0, p(96.0, 100.0));
    click(&mut ed, &ctx, &mut prj, 0, p(130.0, 100.0));
    assert!(shapes(&prj)[0].b.dist(p(130.5, 100.0)) < 0.01, "to the crossing, not to the grid: {:?}", shapes(&prj)[0].b);
    click(&mut ed, &ctx, &mut prj, 0, p(44.0, 100.0));
    type_in(&mut ed, &ctx, &mut prj, "-7.5");
    assert!(shapes(&prj)[0].a.dist(p(47.5, 100.0)) < 0.01, "{:?}", shapes(&prj)[0].a);
}

#[test]
fn the_radius_of_the_first_corner_is_that_of_the_next() {
    let mut prj = page(vec![shape(1, ShapeKind::Rect, p(40.0, 40.0), p(120.0, 100.0))]);
    let (mut ed, ctx) = editor(&mut prj, Trim::Fillet);
    click(&mut ed, &ctx, &mut prj, 0, p(40.0, 40.0));
    click(&mut ed, &ctx, &mut prj, 0, p(48.0, 44.0));
    assert_eq!((shapes(&prj)[0].kind, shapes(&prj)[0].pts.len()), (ShapeKind::Polygon, 5));
    assert!(shapes(&prj)[0].pts[1].dist(p(48.0, 40.0)) < 0.01, "8 mm: {:?}", shapes(&prj)[0].pts);
    click(&mut ed, &ctx, &mut prj, 0, p(120.0, 40.0));
    assert_eq!(shapes(&prj)[0].arcs.iter().filter(|a| **a != 0.0).count(), 2);
    ed.set_tool(Tool::Trim(Trim::Chamfer));
    click(&mut ed, &ctx, &mut prj, 0, p(120.0, 100.0));
    type_in(&mut ed, &ctx, &mut prj, "5");
    let pts = &shapes(&prj)[0].pts;
    assert!(pts.len() == 7 && pts.iter().any(|q| q.dist(p(115.0, 100.0)) < 0.01), "{pts:?}");
}

#[test]
fn a_corner_without_room_stays_chosen_and_escape_lets_it_go() {
    let mut prj = page(vec![shape(1, ShapeKind::Rect, p(40.0, 40.0), p(60.0, 60.0))]);
    let (mut ed, ctx) = editor(&mut prj, Trim::Chamfer);
    click(&mut ed, &ctx, &mut prj, 0, p(40.0, 40.0));
    click(&mut ed, &ctx, &mut prj, 0, p(80.0, 80.0));
    assert_eq!((shapes(&prj)[0].kind, ed.busy()), (ShapeKind::Rect, true));
    assert!(ed.cancel_step() && !ed.busy());
}
