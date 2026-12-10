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
