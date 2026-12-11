use super::*;

#[test]
fn the_canvas_takes_the_room_the_window_leaves() {
    assert_eq!(canvas_size(vec2(900.0, 700.0), 20.0), vec2(900.0, 680.0));
}

#[test]
fn the_canvas_shrinks_to_the_room_that_is_left() {
    assert_eq!(canvas_size(vec2(50.0, 100.0), 20.0), vec2(50.0, 80.0));
    assert_eq!(canvas_size(vec2(-10.0, 10.0), 20.0), vec2(1.0, 1.0));
}

#[test]
fn the_properties_widen_only_as_far_as_the_list_and_the_canvas_leave() {
    let (min, default, max) = PROPS_WIDTH;
    assert!((min..=max).contains(&default));
    // Wide pane: the upper bound.
    assert_eq!(props_max(1400.0, 8.0), max);
    // Middle pane: the room the list (180), two spacings (16) and a usable canvas (120) leave.
    assert_eq!(props_max(700.0, 8.0), 384.0);
    // Narrow pane: never below the least width.
    assert_eq!(props_max(300.0, 8.0), min);
}
