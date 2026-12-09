//! Coordinates of the page editor (F02.6): the base point the status bar measures from,
//! the increment of the keyboard cursor, coordinates in grid units and typed points.
//! View state of the editor like zoom and offset: nothing of it is saved in the project.

use openecraft_core::arrange;
use openecraft_core::geom::P;

/// Increments offered beside the grid size (mm).
pub const INCREMENTS: [f32; 6] = [0.5, 1.0, 2.0, 4.0, 8.0, 16.0];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Coords {
    /// The point coordinates are shown and typed relative to; none: the page origin.
    pub base: Option<P>,
    /// The next click or typed point sets the base point.
    pub picking_base: bool,
    /// Step of the keyboard cursor (mm); none: the grid size.
    pub increment: Option<f32>,
    /// The status bar shows coordinates in steps of the grid instead of mm.
    pub grid_units: bool,
    /// The text of the coordinate entry window while it is open.
    pub entry: Option<String>,
}

impl Coords {
    /// The base point: the page origin when none is set.
    pub fn origin(&self) -> P {
        self.base.unwrap_or_default()
    }

    /// Sets the base point; the page origin is no base point of its own.
    pub fn set_base(&mut self, q: P) {
        self.base = (q != P::default()).then_some(q);
        self.picking_base = false;
    }

    /// The step of the keyboard cursor with grid size `grid`.
    pub fn increment(&self, grid: f32) -> f32 {
        self.increment.filter(|i| i.is_finite() && *i > 0.0).unwrap_or(grid)
    }

    /// `q` relative to the base point, in mm or in steps of `grid`.
    pub fn relative(&self, q: P, grid: f32) -> (f32, f32) {
        let d = q - self.origin();
        if self.grid_units && grid > 0.0 { (d.x / grid, d.y / grid) } else { (d.x, d.y) }
    }

    /// The position `q` as the status bar shows it (`wide`: with labels and unit); `Δ`
    /// marks coordinates relative to a base point other than the origin.
    pub fn readout(&self, q: Option<P>, grid: f32, wide: bool) -> String {
        let Some(q) = q else { return "x –  y –".to_string() };
        let (x, y) = self.relative(q, grid);
        let delta = if self.base.is_some() { "Δ " } else { "" };
        match (wide, self.grid_units && grid > 0.0) {
            (true, false) => format!("{delta}x {x:>7.1}  y {y:>7.1} mm"),
            (true, true) => format!("{delta}x {x:>6.2}  y {y:>6.2} × {grid} mm"),
            (false, false) => format!("{delta}{x:.0} / {y:.0}"),
            (false, true) => format!("{delta}{x:.1} / {y:.1}"),
        }
    }

    /// A typed point ([`arrange::parse_point`]): `x y` and `length<angle` from the base
    /// point, `@dx dy` and `@length<angle` from `last`, and with `!` before them `x y`
    /// and `length<angle` from the page origin.
    pub fn parse(&self, text: &str, last: Option<P>) -> Option<P> {
        let t = text.trim();
        let (page, t) = match t.strip_prefix('!') {
            Some(rest) => (true, rest.trim_start()),
            None => (false, t),
        };
        let q = arrange::parse_point(t, last)?;
        let q = if page || t.starts_with('@') { q } else { q + self.origin() };
        (q.x.is_finite() && q.y.is_finite()).then_some(q)
    }

    /// The settings of the user another editor takes over (increment, grid units); the
    /// base point stays with the view.
    pub fn take_settings(&mut self, from: &Coords) {
        self.increment = from.increment;
        self.grid_units = from.grid_units;
    }
}

#[cfg(test)]
mod tests;
