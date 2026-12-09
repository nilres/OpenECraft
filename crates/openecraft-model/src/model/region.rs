//! Regions (roadmap 2.37, `docs/architecture/domain-model.md#regions`): objects with a closed
//! outline on a page that give the objects inside them structure identifiers and property
//! values. Which objects lie inside is geometry, asked when read ([`Page::regions_at`]); nothing
//! about it is stored on the objects.

use super::properties::Values;
use super::structure::Dt;
use super::Page;
use crate::geom::{dist_to_segment, P, R};
use openecraft_i18n::tr;
use serde::{Deserialize, Serialize};

/// The kind of a region without one: a structure box.
pub const STRUCTURE_BOX: &str = "structure_box";

/// The kinds every project knows (a company may use further keys).
pub const KINDS: [&str; 4] = [STRUCTURE_BOX, "device_box", "macro_box", "mounting_panel"];

/// A region on a page: the objects whose insertion point lies inside `polygon` (edges included)
/// take the aspects of `assigns` instead of the page's and, for properties that opt in
/// (`PropDef::inherit_from_region`), the values of `values`. Regions nest by their geometry: of
/// nested regions the innermost wins.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Region {
    pub id: u64,
    /// Shown name; need not be unique.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// Region type ([`KINDS`] or a company key); empty = [`STRUCTURE_BOX`].
    #[serde(skip_serializing_if = "String::is_empty")]
    pub kind: String,
    /// Corners of the closed outline in page coordinates (at least 3, not crossing itself).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub polygon: Vec<P>,
    /// Structure identifiers the region gives (without prefix signs); `name` is not used.
    #[serde(skip_serializing_if = "crate::model::stored_default", with = "super::structure_refs::box_structure")]
    pub assigns: Dt,
    /// Property values the objects inside take while they have none of their own.
    #[serde(skip_serializing_if = "Values::is_empty")]
    pub values: Values,
}

impl Region {
    /// The kind, [`STRUCTURE_BOX`] for none.
    pub fn kind(&self) -> &str {
        if self.kind.is_empty() { STRUCTURE_BOX } else { &self.kind }
    }

    pub fn bounds(&self) -> R {
        let mut r = R::nothing();
        for q in &self.polygon {
            r.extend(*q);
        }
        r
    }

    /// Area enclosed by the outline.
    pub fn area(&self) -> f32 {
        area(&self.polygon)
    }

    /// Whether `q` lies inside the outline or on it.
    pub fn contains(&self, q: P) -> bool {
        contains(&self.polygon, q)
    }

    /// Whether the outline of `other` lies inside this one (touching included).
    pub fn encloses(&self, other: &[P]) -> bool {
        !other.is_empty() && other.iter().all(|q| self.contains(*q)) && !crosses(&self.polygon, other)
    }

    /// Whether the two outlines overlap without one lying inside the other.
    pub fn overlaps_without_nesting(&self, other: &Region) -> bool {
        crosses(&self.polygon, &other.polygon)
    }

    /// The identifiers the region gives, e.g. `=A1+CAB1` (empty if none).
    pub fn identifiers(&self) -> String {
        self.assigns.structure()
    }
}

/// The edges of a closed outline.
fn edges(poly: &[P]) -> impl Iterator<Item = (P, P)> + '_ {
    (0..poly.len()).map(move |i| (poly[i], poly[(i + 1) % poly.len()]))
}

/// Area of a closed outline (shoelace formula).
pub fn area(poly: &[P]) -> f32 {
    (edges(poly).map(|(a, b)| a.x * b.y - b.x * a.y).sum::<f32>() * 0.5).abs()
}

/// Whether `q` lies inside the closed outline or on it (crossing number).
pub fn contains(poly: &[P], q: P) -> bool {
    if poly.len() < 3 {
        return false;
    }
    if edges(poly).any(|(a, b)| dist_to_segment(q, a, b) < 0.01) {
        return true;
    }
    let mut inside = false;
    for (a, b) in edges(poly) {
        if (a.y > q.y) != (b.y > q.y) && q.x < a.x + (q.y - a.y) * (b.x - a.x) / (b.y - a.y) {
            inside = !inside;
        }
    }
    inside
}

fn cross(o: P, a: P, b: P) -> f32 {
    (a.x - o.x) * (b.y - o.y) - (a.y - o.y) * (b.x - o.x)
}

/// Whether the segments cross at a point inside both (touching and overlapping on a line do not count).
fn segments_cross(a: P, b: P, c: P, d: P) -> bool {
    let (d1, d2) = (cross(c, d, a), cross(c, d, b));
    let (d3, d4) = (cross(a, b, c), cross(a, b, d));
    ((d1 > 0.0 && d2 < 0.0) || (d1 < 0.0 && d2 > 0.0)) && ((d3 > 0.0 && d4 < 0.0) || (d3 < 0.0 && d4 > 0.0))
}

/// Whether an edge of one outline crosses an edge of the other.
fn crosses(a: &[P], b: &[P]) -> bool {
    edges(a).any(|(p1, p2)| edges(b).any(|(q1, q2)| segments_cross(p1, p2, q1, q2)))
}

/// Refuses an outline that is no region: fewer than 3 corners, a coordinate that is no finite
/// number, no area, or edges that cross each other.
pub fn check_polygon(poly: &[P]) -> Result<(), String> {
    if poly.len() < 3 {
        return Err(tr("A region needs at least 3 corners").into());
    }
    if poly.iter().any(|q| !q.x.is_finite() || !q.y.is_finite()) {
        return Err(tr("A corner of the region is no finite number").into());
    }
    if area(poly) <= 0.01 {
        return Err(tr("The outline of the region encloses no area").into());
    }
    let n = poly.len();
    for i in 0..n {
        for j in i + 2..n {
            if i == 0 && j == n - 1 {
                continue;
            }
            if segments_cross(poly[i], poly[(i + 1) % n], poly[j], poly[(j + 1) % n]) {
                return Err(tr("The outline of the region crosses itself").into());
            }
        }
    }
    Ok(())
}

impl Page {
    /// The regions of the page that contain `q`, innermost (smallest) first: the containment
    /// query of `docs/architecture/queries.md#regions`.
    pub fn regions_at(&self, q: P) -> Vec<&Region> {
        let mut v: Vec<&Region> = self.regions.iter().filter(|r| r.bounds().contains(q) && r.contains(q)).collect();
        v.sort_by(|a, b| a.area().total_cmp(&b.area()));
        v
    }

    /// The structure identifiers the structure boxes and regions of the page give.
    pub fn area_structures(&self) -> impl Iterator<Item = &Dt> {
        self.structure_boxes.iter().map(|b| &b.structure).chain(self.regions.iter().map(|r| &r.assigns))
    }

    /// [`Page::area_structures`] to change them.
    pub fn area_structures_mut(&mut self) -> impl Iterator<Item = &mut Dt> {
        self.structure_boxes.iter_mut().map(|b| &mut b.structure).chain(self.regions.iter_mut().map(|r| &mut r.assigns))
    }
}

#[cfg(test)]
mod tests;
