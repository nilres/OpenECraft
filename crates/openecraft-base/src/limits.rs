//! The largest numbers a project takes. They lie far above anything built, and low enough that what counts, places or
//! draws with them neither overflows nor fills the memory. One table by the name of a field or a parameter: commands ask it
//! for their arguments ([`crate::params::check`]), the engine for what a step writes ([`crate::finite::first_beyond`]).
//! A value a project holds already may stay, and a parameter that declares a `maximum` has only that.

/// Pieces, rows and columns.
pub const COUNT: u32 = 1_000_000;
/// First value and step of a counter: the most digits a counter is padded to.
pub const COUNTER: u32 = 1_000_000_000;
/// Sizes and distances in mm (10 km); lengths of cables in m.
pub const SIZE: f64 = 1e7;
/// Places in mm: a point anywhere on Earth in grid coordinates.
pub const PLACE: f64 = 1e10;

/// The largest amount of the number called `name`; none where the name does not tell what it measures.
pub fn of(name: &str) -> Option<f64> {
    Some(match name {
        "count" | "columns" | "rows" => COUNT.into(),
        "start" | "step" => COUNTER.into(),
        "x" | "y" | "z" | "x1" | "y1" | "z1" | "x2" | "y2" | "z2" | "dx" | "dy" | "pos" | "points" | "outline" | "corners" => PLACE,
        "w" | "h" | "d" | "width" | "height" | "depth" | "length" | "thickness" | "diameter" | "radius" | "size" => SIZE,
        "distance" | "clearance" | "segregation" | "spacing" | "gap" | "offset" | "elevation" | "plinth" | "sill" | "lift" => SIZE,
        "grid" | "point_grid" | "bend_radius" | "slot_depth" | "floor_depth" | "pigtail" | "stock_length" | "drop" => SIZE,
        "cable_reserve" | "wire_reserve" | "reserve" | "cut" | "cut_wire" | "cut_cable" | "cut_tube" | "bend_wire" | "bend_cable" | "bend_tube" => SIZE,
        _ => return None,
    })
}

/// The largest amount the number `value` called `name` may have, when it is beyond it.
pub fn exceeded(name: &str, value: f64) -> Option<f64> {
    of(name).filter(|most| value.abs() > *most)
}

/// The refusal of the number `value` at `place` (a parameter, or the path of a field) beyond its limit `most`.
pub fn message(place: &str, value: impl std::fmt::Display, most: f64) -> String {
    openecraft_i18n::tr_fmt!("{}: {} is too large (at most {})", place, value, most)
}

#[cfg(test)]
mod tests;
