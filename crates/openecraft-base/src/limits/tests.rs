use super::*;

#[test]
fn a_limit_leaves_room_for_what_is_built() {
    // A cable to another continent, a building of a kilometre, a plan drawn in grid coordinates, a rack of terminals.
    for (name, value) in [("length", 6.6e6), ("width", 1e6), ("y", 6.2e9), ("x", -6.2e9), ("count", 100_000.0), ("start", 999_999_999.0)] {
        assert_eq!(exceeded(name, value), None, "{name} {value}");
    }
    for (name, value, most) in [("length", 3.4e38, 1e7), ("width", 1e9, 1e7), ("y", 1e30, 1e10), ("x", -1e30, 1e10), ("count", 4_294_967_295.0, 1e6), ("step", 4_294_967_295.0, 1e9)] {
        assert_eq!(exceeded(name, value), Some(most), "{name} {value}");
    }
    assert_eq!(exceeded("power", 1e30), None, "nothing is known of it");
}
