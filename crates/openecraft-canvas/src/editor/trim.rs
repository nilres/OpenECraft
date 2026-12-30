//! The trim tools (roadmap F02.8): cut off, change length, fillet and chamfer, on the graphics under the pointer
//! ([`openecraft_core::trim`]). A shape of a group is trimmed alone.

use super::*;
use openecraft_core::trim::{self, Corner, End, Rounding, Stretch};

/// What a trim tool does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trim {
    CutOff,
    Length,
    Fillet,
    Chamfer,
}

/// What the first click of a trim tool chose; it counts while `Editor::pts` holds the point.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Trimming {
    end: Option<(u64, End, Stretch)>,
    corner: Option<Corner>,
    /// Radius or width of the corners to come, until the tool ends.
    pub(super) size: Option<f32>,
}

/// The radius or width a pointer at `q` gives the corner at `at`: the longer way across or down, so that the grid gives
/// round values.
pub(super) fn corner_size(at: P, q: P) -> f32 {
    (q.x - at.x).abs().max((q.y - at.y).abs())
}

fn rounding(tool: Trim) -> Rounding {
    if tool == Trim::Chamfer { Rounding::Chamfer } else { Rounding::Fillet }
}

impl Editor {
    fn trim_reach(&self) -> f32 {
        (8.0 / self.zoom).max(0.4)
    }

    /// The shapes within `reach` of `q` that can be changed.
    fn trimmable<'a>(&self, prj: &'a Project, page_i: usize, q: P, reach: f32) -> Vec<&'a Shape> {
        let near = self.page_index(prj, page_i).near(q, reach + 0.01);
        let shapes = prj.pages[page_i].graphics().shapes();
        near.of(Kind::Shape).iter().filter_map(|i| shapes.get(*i)).filter(|s| layer_usable(prj, &s.layer)).collect()
    }

    /// The shape whose outline is nearest to `q`.
    fn trimmed_at<'a>(&self, prj: &'a Project, page_i: usize, q: P) -> Option<&'a Shape> {
        let reach = self.trim_reach();
        let near = self.trimmable(prj, page_i, q, reach).into_iter().filter_map(|s| Some((trim::distance(s, q)?, s)));
        near.filter(|(d, _)| *d <= reach).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, s)| s)
    }

    fn end_at(&self, prj: &Project, page_i: usize, q: P) -> Option<(u64, End, Stretch)> {
        let s = self.trimmed_at(prj, page_i, q)?;
        let ends = [End::Start, End::End].into_iter().filter_map(|e| Some((s.id, e, Stretch::of(s, e)?)));
        ends.min_by(|a, b| a.2.end().dist(q).total_cmp(&b.2.end().dist(q)))
    }

    fn corner_at(&self, prj: &Project, page_i: usize, q: P) -> Option<Corner> {
        let reach = self.trim_reach();
        trim::corner_at(self.trimmable(prj, page_i, q, reach).into_iter(), q, reach)
    }

    /// By how much the end goes on: to a crossing with another shape under the pointer, else to the snapped point.
    fn length_to(&self, prj: &Project, page_i: usize, (id, way): (u64, Stretch), world: P, sn: P) -> f32 {
        let others = trim::shown(prj, &prj.pages[page_i]).filter(|s| s.id != id);
        way.by(way.crossing(others, world, self.trim_reach()).unwrap_or(sn))
    }

    /// What a value typed in the second step is measured by.
    pub(super) fn trim_measure(&self, tool: Trim) -> Option<dynamic_input::Measure> {
        self.pts.first()?;
        Some(match tool {
            Trim::CutOff => return None,
            Trim::Length => dynamic_input::Measure::Stretch(self.trimming.end?.2),
            Trim::Fillet | Trim::Chamfer => dynamic_input::Measure::Corner(self.trimming.corner?.at),
        })
    }

    /// A click of a trim tool at `world`, snapped `sn`.
    pub(super) fn trim_click(&mut self, prj: &mut CopyOnWrite<'_>, page_i: usize, tool: Trim, (world, sn): (P, P), out: &mut CanvasOutput) {
        let first = self.pts.is_empty();
        let done = match tool {
            Trim::CutOff => match self.trimmed_at(prj, page_i, world).map(|s| s.id) {
                Some(id) => trim::cut_off(prj.write(), page_i, id, world).map(|_| ()),
                None => Err(tr("No line, arc or outline to trim there").to_string()),
            },
            Trim::Length if first => match self.end_at(prj, page_i, world) {
                Some(end) => {
                    self.trimming.end = Some(end);
                    self.pts = vec![end.2.end()];
                    return;
                }
                None => Err(tr("Click a line, an arc or an open polyline near the end to move").to_string()),
            },
            Trim::Length => {
                let Some((id, end, way)) = self.trimming.end else { return };
                let by = self.length_to(prj, page_i, (id, way), world, sn);
                trim::change_length(prj.write(), page_i, id, end, by)
            }
            Trim::Fillet | Trim::Chamfer if first => match (self.corner_at(prj, page_i, world), self.trimming.size) {
                (Some(corner), Some(size)) => trim::round_corner(prj.write(), page_i, &corner, rounding(tool), size).map(|_| ()),
                (Some(corner), None) => {
                    self.trimming.corner = Some(corner);
                    self.pts = vec![corner.at];
                    return;
                }
                (None, _) => Err(tr("No corner of two straight lines there").to_string()),
            },
            Trim::Fillet | Trim::Chamfer => {
                let Some(corner) = self.trimming.corner else { return };
                let size = corner_size(corner.at, sn);
                let done = trim::round_corner(prj.write(), page_i, &corner, rounding(tool), size).map(|_| ());
                if done.is_ok() {
                    self.trimming.size = Some(size);
                }
                done
            }
        };
        match done {
            Ok(()) => self.pts.clear(),
            // The end or the corner stays chosen for another try.
            Err(e) => out.message = Some(e),
        }
    }

    /// What a click would do.
    pub(super) fn trim_preview(&self, g: &mut EguiDraw<'_>, prj: &Project, page_i: usize, tool: Trim, (world, sn): (P, P)) {
        let page = &prj.pages[page_i];
        let wide = render::SYMBOL_W * 3.0;
        let first = self.pts.is_empty();
        let corner = |g: &mut EguiDraw<'_>, c: &Corner, size: f32| match c.rounded(page, rounding(tool), size) {
            Ok(r) => r.changed.iter().chain(&r.added).for_each(|s| render::draw_shape(g, s, Ink::Ghost)),
            Err(_) => g.circle(c.at, 1.0, render::SYMBOL_W, Ink::Ghost, false),
        };
        match tool {
            Trim::CutOff => {
                let cut = self.trimmed_at(prj, page_i, world).and_then(|s| trim::cut(s, trim::shown(prj, page), world));
                if let Some(c) = cut.filter(|c| c.section.len() > 1) {
                    g.poly(&c.section, false, wide, Ink::Ghost, false);
                }
            }
            Trim::Length if first => {
                if let Some((_, _, way)) = self.end_at(prj, page_i, world) {
                    g.circle(way.end(), 1.0, render::SYMBOL_W, Ink::Ghost, false);
                }
            }
            Trim::Length => {
                let Some((id, end, way)) = self.trimming.end else { return };
                let by = self.length_to(prj, page_i, (id, way), world, sn);
                let s = page.graphics().shapes().iter().find(|s| s.id == id);
                if let Some(s) = s.and_then(|s| trim::stretched(s, end, by)) {
                    render::draw_shape(g, &s, Ink::Ghost);
                }
            }
            Trim::Fillet | Trim::Chamfer if first => {
                if let Some(c) = self.corner_at(prj, page_i, world) {
                    corner(g, &c, self.trimming.size.unwrap_or_default());
                }
            }
            Trim::Fillet | Trim::Chamfer => {
                if let Some(c) = &self.trimming.corner {
                    corner(g, c, corner_size(c.at, sn));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
