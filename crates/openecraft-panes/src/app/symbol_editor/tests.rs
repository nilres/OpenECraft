use super::*;

#[test]
fn the_canvas_takes_the_room_the_window_leaves() {
    assert_eq!(canvas_size(vec2(900.0, 700.0), 20.0), vec2(900.0, 680.0));
}

#[test]
fn the_canvas_does_not_shrink_below_its_least_size() {
    assert_eq!(canvas_size(vec2(50.0, 100.0), 20.0), CANVAS_MIN);
}

#[test]
fn the_properties_column_starts_within_its_range() {
    let (min, default, max) = PROPS_WIDTH;
    assert!(min < default && default < max);
}
