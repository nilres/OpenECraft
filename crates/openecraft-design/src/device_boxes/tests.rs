use super::*;
use crate::model::Wire;

/// An L: the notch is at the top right.
fn l_shape() -> Vec<P> {
    vec![p(40.0, 40.0), p(80.0, 40.0), p(80.0, 60.0), p(120.0, 60.0), p(120.0, 100.0), p(40.0, 100.0)]
}

fn with_l() -> (Project, u64) {
    let mut prj = Project::default();
    let id = add_outline_box(&mut prj, 0, &l_shape(), "", "Control module").unwrap();
    (prj, id)
}

fn symbol(prj: &Project, id: u64) -> &SymbolInst {
    prj.pages[0].symbols.iter().find(|s| s.id == id).unwrap()
}

fn point(prj: &mut Project, at: P, name: &str) -> u64 {
    let rot = direction_at(prj, &prj.pages[0], at).unwrap();
    place_point(prj, 0, at, rot, "", name).unwrap()
}

#[test]
fn a_box_with_corners_holds_what_lies_in_its_outline() {
    let (prj, id) = with_l();
    let b = symbol(&prj, id);
    assert_eq!((b.tag.as_str(), b.pos, b.size), ("-A1", p(40.0, 40.0), Some(p(80.0, 60.0))));
    assert_eq!(corners(&prj, b).unwrap(), l_shape());
    let page = &prj.pages[0];
    assert!(box_at(&prj, page, p(60.0, 80.0)).is_some());
    assert!(box_at(&prj, page, p(100.0, 48.0)).is_none(), "the notch is outside");
    assert!(outline_hit(&l_shape(), p(100.0, 60.0), 0.5));
    assert!(!outline_hit(&l_shape(), p(100.0, 40.0), 0.5), "no edge of the extent");
}

#[test]
fn points_lead_away_from_the_edge_they_are_on() {
    let (prj, _) = with_l();
    let at = |q| direction_at(&prj, &prj.pages[0], q);
    assert_eq!([at(p(60.0, 40.0)), at(p(80.0, 52.0)), at(p(100.0, 60.0)), at(p(120.0, 80.0)), at(p(60.0, 100.0)), at(p(40.0, 60.0))], [Some(0), Some(1), Some(0), Some(1), Some(2), Some(3)]);
    assert_eq!((at(p(60.0, 60.0)), at(p(100.0, 40.0))), (None, None));
    // Drawn the other way round it is the same box.
    let mut prj = Project::default();
    let mut other = l_shape();
    other.reverse();
    add_outline_box(&mut prj, 0, &other, "", "").unwrap();
    assert_eq!(direction_at(&prj, &prj.pages[0], p(100.0, 60.0)), Some(0));
}

#[test]
fn outlines_that_cross_or_hold_nothing_are_refused_and_change_nothing() {
    let (mut prj, id) = with_l();
    let before = prj.to_json();
    let bow = [p(0.0, 0.0), p(40.0, 40.0), p(40.0, 0.0), p(0.0, 20.0)];
    assert!(set_outline(&mut prj, 0, id, &bow).unwrap_err().contains("crosses itself"));
    // On the grid the three corners are two.
    let small = [p(0.0, 0.0), p(1.0, 0.0), p(40.0, 40.0)];
    assert!(set_outline(&mut prj, 0, id, &small).unwrap_err().contains("at least 3 corners"));
    assert!(set_outline(&mut prj, 0, id, &[p(f32::NAN, 0.0), p(40.0, 0.0), p(40.0, 40.0)]).is_err());
    assert_eq!(prj.to_json(), before);
    assert!(add_outline_box(&mut prj, 0, &bow, "", "").is_err());
    assert_eq!(prj.to_json(), before);
}

#[test]
fn four_corners_of_a_rectangle_are_a_box_as_before() {
    let mut prj = Project::default();
    let id = add_outline_box(&mut prj, 0, &[p(80.0, 24.0), p(40.0, 24.0), p(40.0, 64.0), p(80.0, 64.0), p(80.0, 24.0)], "", "").unwrap();
    let mut plain = Project::default();
    add_box(&mut plain, 0, p(40.0, 24.0), p(80.0, 64.0), "", "").unwrap();
    assert!(symbol(&prj, id).outline.is_empty());
    assert_eq!(serde_json::to_value(&prj.pages[0].symbols).unwrap(), serde_json::to_value(&plain.pages[0].symbols).unwrap());
    let text = serde_json::to_string(&plain.pages[0].symbols).unwrap();
    assert!(!text.contains("outline") && !text.contains("scale_texts"), "older files stay as they are: {text}");
}

#[test]
fn points_follow_the_edge_that_moves_and_their_wires_with_them() {
    let (mut prj, id) = with_l();
    let top = point(&mut prj, p(100.0, 60.0), "L");
    let still = point(&mut prj, p(60.0, 40.0), "N");
    let pin = crate::ops::attached_wire_ends(&prj.symbol_table(), &prj.pages[0], &BTreeSet::from([top]));
    assert!(pin.is_empty());
    prj.pages[0].wires.push(Wire { id: 900, a: p(100.0, 56.0), b: p(100.0, 20.0), ..Default::default() });
    let mut to = l_shape();
    to[2].y = 72.0;
    to[3].y = 72.0;
    set_outline(&mut prj, 0, id, &to).unwrap();
    assert_eq!((symbol(&prj, top).pos, symbol(&prj, still).pos), (p(100.0, 72.0), p(60.0, 40.0)));
    let w = prj.pages[0].wires.iter().find(|w| w.id == 900).unwrap();
    assert_eq!((w.a, w.b), (p(100.0, 68.0), p(100.0, 20.0)));
    assert_eq!(points_of(&prj, &prj.pages[0], id).len(), 2);
}

/// A wire going up from the connection of a point on an edge that faces up.
fn wire_up(prj: &mut Project, id: u64, at: P) {
    prj.pages[0].wires.push(Wire { id, a: at - p(0.0, 4.0), b: at - p(0.0, 24.0), ..Default::default() });
}

fn wire_start(prj: &Project, id: u64) -> P {
    prj.pages[0].wires.iter().find(|w| w.id == id).unwrap().a
}

#[test]
fn points_that_move_past_each_other_keep_their_own_wires() {
    let (mut prj, id) = with_l();
    let l = point(&mut prj, p(48.0, 40.0), "L");
    let n = point(&mut prj, p(56.0, 40.0), "N");
    wire_up(&mut prj, 900, p(48.0, 40.0));
    wire_up(&mut prj, 901, p(56.0, 40.0));
    let before = prj.to_json();
    let from = Shape::of(&prj, &prj.pages[0], id).unwrap();
    let mut to = l_shape();
    // Corner by corner of the grid, as it is dragged.
    for x in [44.0, 48.0, 52.0, 56.0] {
        to[0].x = x;
        reshape(&mut prj, 0, id, &from, &to).unwrap();
        let (a, b) = (symbol(&prj, l).pos, symbol(&prj, n).pos);
        assert!(!a.same(b), "{x}");
        assert_eq!((wire_start(&prj, 900), wire_start(&prj, 901)), (a - p(0.0, 4.0), b - p(0.0, 4.0)), "{x}");
        if x == 52.0 {
            assert_eq!((a, b), (p(60.0, 40.0), p(56.0, 40.0)), "a point still on its edge stays");
        }
    }
    reshape(&mut prj, 0, id, &from, &from.corners).unwrap();
    assert_eq!(prj.to_json(), before);
}

#[test]
fn a_corner_moved_onto_a_point_keeps_the_wires_of_both() {
    let (mut prj, id) = with_l();
    let corner = point(&mut prj, p(40.0, 40.0), "1");
    let l = point(&mut prj, p(48.0, 40.0), "2");
    wire_up(&mut prj, 900, p(40.0, 40.0));
    wire_up(&mut prj, 901, p(48.0, 40.0));
    let mut to = l_shape();
    to[0].x = 48.0;
    set_outline(&mut prj, 0, id, &to).unwrap();
    let (a, b) = (symbol(&prj, corner).pos, symbol(&prj, l).pos);
    assert!(!a.same(b));
    assert_eq!((wire_start(&prj, 900), wire_start(&prj, 901)), (a - p(0.0, 4.0), b - p(0.0, 4.0)));
}

#[test]
fn the_left_edge_of_a_rectangle_moved_to_the_right_one_keeps_the_wires() {
    let mut prj = Project::default();
    let id = add_box(&mut prj, 0, p(40.0, 40.0), p(80.0, 80.0), "", "").unwrap();
    let left = place_point(&mut prj, 0, p(40.0, 60.0), 0, "", "1").unwrap();
    let right = place_point(&mut prj, 0, p(80.0, 60.0), 0, "", "2").unwrap();
    wire_up(&mut prj, 900, p(40.0, 60.0));
    wire_up(&mut prj, 901, p(80.0, 60.0));
    resize(&mut prj, 0, id, R::from_points(p(80.0, 40.0), p(124.0, 80.0))).unwrap();
    assert_eq!((symbol(&prj, left).pos, symbol(&prj, right).pos), (p(80.0, 60.0), p(124.0, 60.0)));
    assert_eq!((wire_start(&prj, 900), wire_start(&prj, 901)), (p(80.0, 56.0), p(124.0, 56.0)));
}

#[test]
fn a_point_left_off_the_outline_keeps_its_device() {
    let (mut prj, id) = with_l();
    let left = point(&mut prj, p(100.0, 60.0), "L");
    // Other corners: no edge to follow.
    set_outline(&mut prj, 0, id, &[p(40.0, 40.0), p(80.0, 40.0), p(80.0, 100.0), p(40.0, 100.0), p(20.0, 72.0)]).unwrap();
    let s = symbol(&prj, left);
    assert_eq!((s.pos, s.tag.as_str()), (p(100.0, 60.0), "-A1"));
    assert!(!on_own_box(&prj, &prj.pages[0], s), "it shows its own tag");
    assert!(points_of(&prj, &prj.pages[0], id).is_empty());
}

#[test]
fn a_corner_dragged_away_and_back_puts_the_points_back() {
    let (mut prj, id) = with_l();
    let a = point(&mut prj, p(120.0, 68.0), "1");
    let b = point(&mut prj, p(120.0, 92.0), "2");
    let before = prj.to_json();
    let from = Shape::of(&prj, &prj.pages[0], id).unwrap();
    let mut to = l_shape();
    to[4] = p(120.0, 72.0);
    reshape(&mut prj, 0, id, &from, &to).unwrap();
    let (pa, pb) = (symbol(&prj, a).pos, symbol(&prj, b).pos);
    assert!(!pa.same(pb), "two points never share a place: {pa:?}");
    reshape(&mut prj, 0, id, &from, &from.corners).unwrap();
    assert_eq!(prj.to_json(), before);
}

#[test]
fn resizing_stretches_the_outline_and_takes_its_points_along() {
    let (mut prj, id) = with_l();
    let right = point(&mut prj, p(120.0, 80.0), "L");
    resize(&mut prj, 0, id, R::from_points(p(40.0, 40.0), p(200.0, 100.0))).unwrap();
    assert_eq!(corners(&prj, symbol(&prj, id)).unwrap()[2], p(120.0, 60.0));
    assert_eq!(symbol(&prj, right).pos, p(200.0, 80.0));
}

#[test]
fn a_turned_box_turns_its_outline_and_a_mirrored_one_keeps_it() {
    let (mut prj, id) = with_l();
    let i = prj.pages[0].symbols.iter().position(|s| s.id == id).unwrap();
    prj.pages[0].symbols[i].mirror = true;
    assert_eq!(corners(&prj, &prj.pages[0].symbols[i]).unwrap(), l_shape());
    prj.pages[0].symbols[i].mirror = false;
    prj.pages[0].symbols[i].rot = 1;
    let turned = corners(&prj, &prj.pages[0].symbols[i]).unwrap();
    assert_eq!(turned[1] - turned[0], p(0.0, 40.0), "the top edge faces right");
    let middle = turned[0] + p(0.0, 20.0);
    assert_eq!(direction_at(&prj, &prj.pages[0], middle), Some(1));
    // Setting the corners makes it a box without a turn, at the same place.
    set_outline(&mut prj, 0, id, &turned).unwrap();
    assert_eq!((symbol(&prj, id).rot, corners(&prj, symbol(&prj, id)).unwrap()), (0, turned));
}

#[test]
fn new_points_are_placed_along_the_edges_of_the_outline() {
    let (prj, _) = with_l();
    let q = free_place(&prj, &prj.pages[0], &l_shape()).unwrap();
    assert!(outline_hit(&l_shape(), q, 0.01), "{q:?}");
    assert_eq!(direction_at(&prj, &prj.pages[0], q), Some(0));
    // A slanted edge offers only its points on the grid.
    assert_eq!(grid_points((p(0.0, 0.0), p(16.0, 8.0))), [p(8.0, 4.0)]);
}

#[test]
fn a_point_is_entered_with_the_device_before_the_colon() {
    let known = |tags: &'static [&'static str]| move |t: &str| tags.contains(&t);
    assert_eq!(split_point("-A1:L", known(&["-A1"])), ("-A1", "L"));
    assert_eq!(split_point(" -A1 : L ", known(&[])), ("-A1", "L"));
    assert_eq!(split_point("-A1:L:1", known(&["-A1"])), ("-A1", "L:1"));
    assert_eq!(split_point("-A1", known(&["-A1"])), ("-A1", ""));
    // A device of an older file with a colon in its tag is known first.
    assert_eq!(split_point("-A:1", known(&["-A:1"])), ("-A:1", ""));
    assert_eq!(split_point("-A:1:L", known(&["-A:1"])), ("-A:1", "L"));

    let (prj, _) = with_l();
    let entered = |t: &str| entered_point(&prj, 0, p(60.0, 40.0), t);
    assert_eq!(entered("-A1:L"), Some(("-A1".into(), "L".into())));
    for designation in ["L", "+24V", "+24V:1", "X1:3", "-A1", "-A1:", ":L", "13"] {
        assert_eq!(entered(designation), None, "{designation}");
    }
}

#[test]
fn a_nested_box_takes_the_tag_of_the_box_around_it() {
    let (mut prj, outer) = with_l();
    let inner = add_box(&mut prj, 0, p(48.0, 68.0), p(72.0, 92.0), "-X1", "").unwrap();
    let deep = add_box(&mut prj, 0, p(52.0, 72.0), p(60.0, 80.0), "-F1", "").unwrap();
    let beside = add_box(&mut prj, 0, p(88.0, 40.0), p(112.0, 56.0), "-X2", "").unwrap();
    point(&mut prj, p(56.0, 68.0), "1");
    assert_eq!(outer_box(&prj, &prj.pages[0], inner).map(|b| b.id), Some(outer));
    assert_eq!(outer_box(&prj, &prj.pages[0], deep).map(|b| b.id), Some(inner), "the smallest one around it");
    assert!(outer_box(&prj, &prj.pages[0], beside).is_none(), "in the extent, not in the outline");
    assert!(nest(&mut prj, 0, beside, true).is_err());
    nest(&mut prj, 0, deep, true).unwrap();
    assert_eq!(symbol(&prj, deep).tag, "-X1-F1");
    // What is nested in it goes along, and its points.
    nest(&mut prj, 0, inner, true).unwrap();
    assert_eq!((symbol(&prj, inner).tag.as_str(), symbol(&prj, deep).tag.as_str()), ("-A1-X1", "-A1-X1-F1"));
    assert_eq!(points_of(&prj, &prj.pages[0], inner).len(), 1);
    nest(&mut prj, 0, inner, false).unwrap();
    assert_eq!((symbol(&prj, inner).tag.as_str(), symbol(&prj, deep).tag.as_str()), ("-X1", "-X1-F1"));
}

#[test]
fn taking_a_box_out_keeps_the_structure_of_its_device() {
    let mut prj = Project::default();
    prj.pages[0].function = "A".into();
    let outer = add_box(&mut prj, 0, p(40.0, 40.0), p(120.0, 120.0), "=B-A1", "").unwrap();
    let inner = add_box(&mut prj, 0, p(48.0, 48.0), p(104.0, 104.0), "=B-X1", "").unwrap();
    let deep = add_box(&mut prj, 0, p(56.0, 56.0), p(80.0, 80.0), "=B-F1", "").unwrap();
    let before = prj.to_json();
    for id in [outer, inner, deep] {
        nest(&mut prj, 0, id, false).unwrap();
    }
    assert_eq!(prj.to_json(), before, "boxes that are not nested stay as they are");
    nest(&mut prj, 0, inner, true).unwrap();
    nest(&mut prj, 0, deep, true).unwrap();
    assert_eq!(symbol(&prj, deep).tag, "=B-A1-X1-F1");
    let nested = prj.to_json();
    nest(&mut prj, 0, deep, true).unwrap();
    assert_eq!(prj.to_json(), nested, "nested already");
    nest(&mut prj, 0, deep, false).unwrap();
    nest(&mut prj, 0, inner, false).unwrap();
    assert_eq!(prj.to_json(), before);
    // A box that is no device of its own has nothing to take away.
    set_role(&mut prj, 0, inner, DeviceBoxRole::View).unwrap();
    assert!(nest(&mut prj, 0, inner, false).is_ok());
    assert!(nest(&mut prj, 0, inner, true).is_err());
}

#[test]
fn a_box_is_not_nested_in_its_own_device() {
    let (mut prj, id) = with_l();
    let around = add_box(&mut prj, 0, p(20.0, 20.0), p(140.0, 120.0), "-A1", "").unwrap();
    set_role(&mut prj, 0, around, DeviceBoxRole::Extension).unwrap();
    assert!(outer_box(&prj, &prj.pages[0], id).is_none());
    let before = prj.to_json();
    assert!(nest(&mut prj, 0, id, true).is_err());
    assert_eq!(prj.to_json(), before);
    // Nor in a device nested in it; the next box around them is offered.
    set_role(&mut prj, 0, around, DeviceBoxRole::Device).unwrap();
    set_tag(&mut prj, 0, around, "-A1-X1");
    set_tag(&mut prj, 0, id, "-A1");
    assert!(outer_box(&prj, &prj.pages[0], id).is_none());
    let third = add_box(&mut prj, 0, p(12.0, 12.0), p(160.0, 140.0), "-A9", "").unwrap();
    assert_eq!(outer_box(&prj, &prj.pages[0], id).map(|b| b.id), Some(third));
}

#[test]
fn a_tag_that_is_taken_is_not_nested() {
    let (mut prj, _) = with_l();
    let inner = add_box(&mut prj, 0, p(48.0, 68.0), p(72.0, 92.0), "-X1", "").unwrap();
    add_box(&mut prj, 0, p(200.0, 40.0), p(240.0, 80.0), "-A1-X1", "").unwrap();
    let before = prj.to_json();
    assert!(nest(&mut prj, 0, inner, true).is_err());
    assert_eq!(prj.to_json(), before);
}

#[test]
fn wires_are_routed_through_the_notch_and_not_through_the_box() {
    let (prj, _) = with_l();
    let area = R::from_points(p(0.0, 0.0), p(160.0, 140.0));
    let way = |b: P| crate::routing::search(&prj.symbol_table(), &prj.pages[0], area, p(100.0, 20.0), b, crate::routing::SQUARE);
    assert_eq!(way(p(100.0, 52.0)), Some(vec![p(100.0, 20.0), p(100.0, 52.0)]));
    assert_eq!(way(p(60.0, 80.0)), None);
}
