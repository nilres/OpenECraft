//! Still pictures of a simulation: pages with the live state as SVG (as PDF in
//! `openecraft-formats`), and the timing diagram of what was recorded.

use super::live;
use super::trace::{self, Recorder};
use super::Run;
use crate::analysis::Analysis;
use crate::model::Project;

/// Width of the timing diagram, mm.
pub const WIDTH: f32 = 277.0;

/// A page with the live state of the simulation as SVG: the wires in the colour of
/// their state, the working loads, the actuated contacts and the way the currents run.
pub fn page_svg(run: &Run, prj: &Project, an: &Analysis, page: usize) -> String {
    let state = live::page(run, prj, &an.netlist, page);
    crate::svg::page_svg_drawn(prj, an, page, &state.opts(), &|d| live::draw(d, &state, None))
}

/// The timing diagram of what was recorded up to the time `end` as SVG.
pub fn timing_svg(rec: &Recorder, end: f64) -> String {
    crate::svg::drawing_svg(WIDTH, trace::height(rec.traces.len()), |d| trace::draw(d, rec, 0.0, end.max(1e-3), WIDTH))
}

#[cfg(test)]
mod tests;
