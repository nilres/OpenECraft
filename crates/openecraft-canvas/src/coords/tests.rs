use super::*;
use openecraft_core::geom::p;

fn based(x: f32, y: f32) -> Coords {
    let mut c = Coords::default();
    c.set_base(p(x, y));
    c
}

#[test]
fn the_base_point_is_the_origin_until_one_is_set() {
    let mut c = Coords { picking_base: true, ..Coords::default() };
    assert_eq!(c.origin(), p(0.0, 0.0));
    c.set_base(p(40.0, 20.0));
    assert_eq!(c.base, Some(p(40.0, 20.0)));
    assert!(!c.picking_base, "setting it ends picking");
    c.set_base(p(0.0, 0.0));
    assert_eq!(c.base, None, "the origin is no base point of its own");
}

#[test]
fn the_increment_is_the_grid_size_unless_one_is_chosen() {
    let mut c = Coords::default();
    assert_eq!(c.increment(4.0), 4.0);
    c.increment = Some(0.5);
    assert_eq!(c.increment(4.0), 0.5);
    for bad in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        c.increment = Some(bad);
        assert_eq!(c.increment(2.0), 2.0, "{bad}");
    }
}

#[test]
fn positions_are_shown_relative_to_the_base_point() {
    let c = based(40.0, 20.0);
    assert_eq!(c.relative(p(52.0, 12.0), 4.0), (12.0, -8.0));
    assert_eq!(c.readout(Some(p(52.0, 12.0)), 4.0, true), "Δ x    12.0  y    -8.0 mm");
    assert_eq!(c.readout(Some(p(52.0, 12.0)), 4.0, false), "Δ 12 / -8");
    let origin = Coords::default();
    assert_eq!(origin.readout(Some(p(52.0, 12.0)), 4.0, true), "x    52.0  y    12.0 mm", "no Δ at the origin");
    assert_eq!(origin.readout(None, 4.0, true), "x –  y –");
}

#[test]
fn grid_units_count_steps_of_the_grid() {
    let mut c = based(40.0, 20.0);
    c.grid_units = true;
    assert_eq!(c.relative(p(52.0, 10.0), 4.0), (3.0, -2.5));
    assert_eq!(c.readout(Some(p(52.0, 10.0)), 4.0, true), "Δ x   3.00  y  -2.50 × 4 mm");
    assert_eq!(c.readout(Some(p(52.0, 10.0)), 4.0, false), "Δ 3.0 / -2.5");
    // Without a grid size the view stays in mm.
    assert_eq!(c.relative(p(52.0, 10.0), 0.0), (12.0, -10.0));
}

#[test]
fn typed_points_start_from_the_base_point_the_last_point_or_the_page_origin() {
    let c = based(40.0, 20.0);
    let last = Some(p(100.0, 100.0));
    assert_eq!(c.parse("8 4", last), Some(p(48.0, 24.0)));
    assert_eq!(c.parse("@8 4", last), Some(p(108.0, 104.0)));
    assert_eq!(c.parse("!8 4", last), Some(p(8.0, 4.0)));
    assert_eq!(c.parse(" ! 8, 4 ", last), Some(p(8.0, 4.0)));
    let near = |a: Option<P>, b: P| a.is_some_and(|a| a.dist(b) < 1e-3);
    assert!(near(c.parse("10<0", last), p(50.0, 20.0)), "polar from the base point");
    assert!(near(c.parse("@10<90", last), p(100.0, 90.0)), "polar from the last point");
    assert!(near(c.parse("!10<180", last), p(-10.0, 0.0)));
    // Without a base point `x y` is a page coordinate.
    assert_eq!(Coords::default().parse("8 4", None), Some(p(8.0, 4.0)));
    assert_eq!(c.parse("@8 4", None), None, "relative needs a last point");
    assert_eq!(c.parse("!", last), None);
    assert_eq!(c.parse("8", last), None);
    assert_eq!(based(f32::MAX, 0.0).parse("1e38 0", None), None, "an overflow gives no point");
}

#[test]
fn another_editor_takes_the_settings_but_not_the_base_point() {
    let from = Coords { base: Some(p(4.0, 4.0)), picking_base: true, increment: Some(1.0), grid_units: true, entry: Some("1 2".into()) };
    let mut to = Coords::default();
    to.take_settings(&from);
    assert_eq!(to, Coords { increment: Some(1.0), grid_units: true, ..Coords::default() });
}
