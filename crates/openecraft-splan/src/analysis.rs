//! Devices, connection points and nets of a sheet, read from its drawing.
//!
//! - A wire is a line that is part of no component.
//! - Two wires are joined where one ends on the other or a solder point lies on both, not where they cross.
//! - A connection point is an end of a wire on the drawing of a component. Its name is the contact of the component,
//!   else the nearest text in it, else its place.
//! - The name of a potential is the text at the arrow of a wire.
//!
//! What stays unclear is a [`Finding`]; nothing is joined by a guess.

mod bundles;
mod component;
mod frame;
pub mod geometry;
mod names;

pub use component::{Component, Origin, Pin};
pub(crate) use names::is_strip;
pub use frame::{in_margin, Frame};

use openecraft_import::union::Groups;
use crate::file::{Kind, Object, Point, Sheet};
use geometry::*;
use openecraft_import::model::LossKind;

/// Tenths of a millimetre: a point lies on a line.
pub const NEAR: f64 = 3.0;
/// An end this far behind a crossed line was drawn over it by hand.
const OVERSHOOT: f64 = 15.0;

/// Something to report, with its place in tenths of a millimetre where it has one.
#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub kind: LossKind,
    pub text: &'static str,
    pub place: String,
}

/// Millimetres of a point, for a report.
pub fn place(p: Point) -> String {
    format!("{:.0}/{:.0} mm", p.0 / 10.0, p.1 / 10.0)
}

/// The named end of a wire.
#[derive(Clone, Debug, PartialEq)]
pub struct Named {
    pub at: Point,
    pub name: String,
    /// The text that says it; `None` for a name the importer made.
    pub text: Option<usize>,
}

#[derive(Clone, Debug, Default)]
pub struct Net {
    /// Its wires, as indexes of the objects of the sheet.
    pub wires: Vec<usize>,
    /// Component and connection point.
    pub pins: Vec<(usize, usize)>,
    pub ends: Vec<Named>,
}

/// What a sheet shows. Objects are given by their index on the sheet.
#[derive(Default)]
pub struct Content<'a> {
    pub components: Vec<Component<'a>>,
    pub nets: Vec<Net>,
    pub graphics: Vec<usize>,
    pub images: Vec<usize>,
    /// The small polygons at the ends of wires.
    pub arrow_heads: Vec<(usize, usize)>,
    /// Texts that belong to nothing.
    pub texts: Vec<usize>,
    pub findings: Vec<Finding>,
}

impl Content<'_> {
    pub(crate) fn find(&mut self, kind: LossKind, text: &'static str, place: String) {
        self.findings.push(Finding { kind, text, place });
    }

    /// The component a point lies on.
    pub fn component_at(&self, p: Point) -> Option<usize> {
        let nearest = self.components.iter().enumerate().map(|(i, c)| (c.distance(p), i)).min_by(|a, b| a.0.total_cmp(&b.0))?;
        (nearest.0 <= NEAR).then_some(nearest.1)
    }

    /// The connection point of component `c` a wire meets at `p`.
    pub fn pin_at(&self, c: usize, p: Point) -> Option<usize> {
        let c = &self.components[c];
        c.pins.iter().position(|pin| c.same_pin(pin.at, p))
    }
}

/// Sorts the objects of a sheet and joins its wires.
pub fn analyze<'a>(sheet: &'a Sheet, number: usize, frame: Option<&Frame>) -> Content<'a> {
    let mut content = Content::default();
    let objects = &sheet.objects;
    let (mut wires, mut small, mut dots, mut texts, mut groups) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for (i, o) in objects.iter().enumerate() {
        if frame.is_some_and(|f| f.holds(o)) {
            continue;
        }
        match o.kind {
            Kind::Component => content.components.push(Component::new(o, Origin::Component)),
            Kind::Line => wires.push(i),
            Kind::Polygon if Area::of(&o.points).longest() <= 30.0 => small.push(i),
            Kind::Dot => dots.push(o.points[0]),
            Kind::Text | Kind::TextBlock if o.text.trim().is_empty() => {}
            Kind::Text | Kind::TextBlock => texts.push(i),
            Kind::Image => content.images.push(i),
            Kind::Group => groups.push(o),
            _ => content.graphics.push(i),
        }
    }
    // A group without the data of a component, such as a part of a valve, and an image wires end at are devices too.
    content.components.extend(groups.into_iter().map(|o| Component::new(o, Origin::Group)));
    let images: Vec<Component> = content.images.iter().map(|&i| Component::new(&objects[i], Origin::Image)).collect();
    content.components.extend(images);

    let entries = bundles::split(objects, &mut wires, &texts, &dots, &mut content);
    let mut net_of = Groups::new(wires.len());
    join(objects, &wires, &dots, &mut net_of, &mut content);
    let arrows = arrows(objects, &wires, &small, &mut content);
    pins(objects, &wires, &mut net_of, &mut content);

    let mut index = std::collections::HashMap::new();
    let mut net = Vec::new();
    for (w, &wire) in wires.iter().enumerate() {
        let n = *index.entry(net_of.root(w)).or_insert(content.nets.len());
        if n == content.nets.len() {
            content.nets.push(Net::default());
        }
        content.nets[n].wires.push(wire);
        net.push(n);
    }
    for (c, component) in content.components.iter_mut().enumerate() {
        for (p, pin) in component.pins.iter_mut().enumerate() {
            pin.net = net[pin.wire];
            content.nets[pin.net].pins.push((c, p));
        }
    }
    names::assign(names::Drawing { objects, wires: &wires, net: &net, texts: &texts, arrows, entries, number }, &mut content);
    content
}

/// Ends of the wire, each with the point before it and whether it has an arrow.
fn ends(o: &Object) -> [(Point, Point, bool); 2] {
    let p = &o.points;
    let n = p.len();
    [(p[0], p[1.min(n - 1)], o.arrow_start), (p[n - 1], p[n.saturating_sub(2)], o.arrow_end)]
}

fn join(objects: &[Object], wires: &[usize], dots: &[Point], nets: &mut Groups, content: &mut Content) {
    let on = |p: Point, w: usize| on_line(p, &objects[wires[w]].points, NEAR);
    for i in 0..wires.len() {
        for (end, ..) in ends(&objects[wires[i]]) {
            for j in 0..wires.len() {
                if i != j && on(end, j) {
                    nets.join(i, j);
                }
            }
        }
    }
    for i in 0..wires.len() {
        for (end, before, arrow) in ends(&objects[wires[i]]) {
            for j in 0..wires.len() {
                if !arrow && i != j && nets.root(i) != nets.root(j) && overshoots(end, before, &objects[wires[j]].points).next().is_some() {
                    nets.join(i, j);
                    content.find(LossKind::Different, "end of a wire a little behind the line it crosses, joined", place(end));
                }
            }
        }
    }
    for &dot in dots {
        let at: Vec<usize> = (0..wires.len()).filter(|&w| on(dot, w)).collect();
        for w in at.iter().skip(1) {
            nets.join(at[0], *w);
        }
        if at.is_empty() {
            content.find(LossKind::Ambiguous, "solder point on no wire", place(dot));
        }
    }
}

/// The segments of `line` that `end` was drawn over.
pub fn overshoots(end: Point, before: Point, line: &[Point]) -> impl Iterator<Item = (Point, Point)> + '_ {
    segments(line).filter(move |&(a, b)| {
        let d = distance(end, a, b);
        d > NEAR && d <= OVERSHOOT && cross(end, before, a, b)
    })
}

/// An end of wire `.0` with an arrow, and the point before it.
type Arrow = (usize, Point, Point);

fn arrows(objects: &[Object], wires: &[usize], small: &[usize], content: &mut Content) -> Vec<Arrow> {
    let mut arrows: Vec<Arrow> = Vec::new();
    for (w, &wire) in wires.iter().enumerate() {
        arrows.extend(ends(&objects[wire]).into_iter().filter(|e| e.2).map(|e| (w, e.0, e.1)));
    }
    for &polygon in small {
        let middle = Area::of(&objects[polygon].points).middle();
        let all = wires.iter().enumerate().flat_map(|(w, &wire)| ends(&objects[wire]).map(|e| (length(middle, e.0), w, e)));
        match all.min_by(|a, b| a.0.total_cmp(&b.0)).filter(|n| n.0 <= 25.0) {
            Some((_, w, (end, before, _))) => {
                content.arrow_heads.push((polygon, wires[w]));
                if !arrows.iter().any(|a| a.0 == w && length(a.1, end) < 1.0) {
                    arrows.push((w, end, before));
                }
            }
            None => content.graphics.push(polygon),
        }
    }
    arrows
}

/// Points of a wire at which it runs back on itself: a jumper that touches a device on its way.
pub fn turns(points: &[Point]) -> impl Iterator<Item = usize> + '_ {
    (1..points.len().saturating_sub(1)).filter(|&k| {
        let (a, m, b) = (points[k - 1], points[k], points[k + 1]);
        let (v, w) = ((a.0 - m.0, a.1 - m.1), (b.0 - m.0, b.1 - m.1));
        let (l, n) = (v.0.hypot(v.1), w.0.hypot(w.1));
        l > 1.0 && n > 1.0 && (v.0 * w.0 + v.1 * w.1) / (l * n) > 0.98
    })
}

fn pins(objects: &[Object], wires: &[usize], nets: &mut Groups, content: &mut Content) {
    for (w, &wire) in wires.iter().enumerate() {
        let points = &objects[wire].points;
        for k in [0, points.len() - 1].into_iter().chain(turns(points)) {
            let Some(c) = content.component_at(points[k]) else { continue };
            match content.pin_at(c, points[k]) {
                Some(p) => nets.join(content.components[c].pins[p].wire, w),
                None => content.components[c].pins.push(Pin { at: points[k], wire: w, ..Default::default() }),
            }
        }
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
pub(crate) use tests::{device, line, sheet, text};
