//! How a wire of the processing list runs (roadmap F26.8): the bundles of the 3D routing it is tied into, the direction it
//! leaves its two connection points in, and the cable ducts and routing paths it runs through. Everything is read from
//! the routing of the panel layout; what that does not know stays empty.

use crate::analysis::Analysis;
use crate::harness::{self, HarnessWire};
use crate::model::Project;
use crate::panel::{self, DuctRun, EndKind, RoutedWire};
use crate::routing3d::{self, grid::dist_to_segment, RouteKind, RoutedItem, RoutingPath};
use openecraft_parts::vec3::{add, dist, dot, norm, scale, sub, V3};
use std::collections::HashMap;

/// Between the ducts and paths of a track, in the order the wire runs through them.
pub(crate) const THEN: &str = " > ";

/// Columns of [`Ways::of`], behind the others of the processing list.
pub(crate) const COLUMNS: usize = 4;

/// The ways of the wires of a project.
pub(crate) struct Ways<'a> {
    prj: &'a Project,
    an: &'a Analysis,
    /// Where the enclosures stand in the layout.
    at: Vec<V3>,
    /// The 3D routes of the wires (by their place in the wiring) and of the cables as a whole.
    wires: HashMap<usize, usize>,
    cables: HashMap<&'a str, usize>,
    /// The bundles of each route.
    bundles: HashMap<usize, Vec<usize>>,
    /// The wires of the wiring not taken by a row yet, by their two ends.
    left: HashMap<[String; 2], Vec<usize>>,
}

impl<'a> Ways<'a> {
    pub(crate) fn new(prj: &'a Project, an: &'a Analysis) -> Ways<'a> {
        let mut w = Ways { prj, an, at: panel::positions(&prj.layout), wires: HashMap::new(), cables: HashMap::new(), bundles: HashMap::new(), left: HashMap::new() };
        for (i, it) in an.routing.items.iter().enumerate() {
            match (it.wire, it.kind) {
                (Some(wire), _) => {
                    w.wires.insert(wire, i);
                }
                (None, RouteKind::Cable) if it.core.is_none() => {
                    w.cables.insert(&it.key, i);
                }
                _ => {}
            }
        }
        for (n, b) in an.routing.bundles.iter().enumerate() {
            for &i in &b.items {
                w.bundles.entry(i).or_default().push(n);
            }
        }
        for (i, wire) in an.wiring.iter().enumerate() {
            w.left.entry(harness::key(&wire.from, &wire.to)).or_default().push(i);
        }
        w
    }

    /// The fields of a single wire of the panel layout.
    pub(crate) fn of_panel(&self, wire: &RoutedWire) -> [String; COLUMNS] {
        self.an.wiring.iter().position(|w| std::ptr::eq(w, wire)).map(|i| self.of(i, false)).unwrap_or_default()
    }

    /// The fields of a harness wire, from its first to its second end; empty where the panel layout does not route it.
    /// Each wire of the layout goes to one of the wires between the same points.
    pub(crate) fn of_harness(&mut self, w: &HarnessWire) -> [String; COLUMNS] {
        let (from, to) = (harness::joined(&w.from), harness::joined(&w.to));
        let wiring = &self.an.wiring;
        let same = |r: &RoutedWire| (&r.cable, &r.number, &r.color, &r.cross_section) == (&w.cable, &w.number, &w.color, &w.cross_section);
        let Some(wire) = self.left.get_mut(&harness::key(&from, &to)).and_then(|l| l.iter().position(|&i| same(&wiring[i])).map(|n| l.remove(n))) else {
            return Default::default();
        };
        self.of(wire, wiring[wire].from != from)
    }

    /// Bundles, direction at the first and at the second end, track; `turned`: from its second end to its first.
    fn of(&self, wire: usize, turned: bool) -> [String; COLUMNS] {
        // The routes shown until the routing is ready are those of an earlier state.
        if self.an.routes_pending {
            return Default::default();
        }
        let w = &self.an.wiring[wire];
        let route = self.wires.get(&wire);
        // A core runs in the bundles of its cable.
        let tied = route.or_else(|| self.cables.get(w.cable.as_str())).and_then(|i| self.bundles.get(i));
        let bundles: Vec<String> = tied.into_iter().flatten().map(|b| format!("B{}", b + 1)).collect();
        let mut ends = [self.leaves(w.enclosure, w.items.0, w.ends.0, w.axes.0), self.leaves(w.last_enclosure(), w.items.1, w.ends.1, w.axes.1)];
        let mut track = self.runs_through(w, route.map(|&i| &self.an.routing.items[i])).unwrap_or_default();
        if turned {
            ends.reverse();
            track.reverse();
        }
        let [from, to] = ends;
        [bundles.join(" "), from, to, track.join(THEN)]
    }

    /// The direction a wire leaves its connection point on `item` in, as seen on the face the device is mounted on.
    /// Empty where the part does not say it: a connection point made from a function template has an assumed one.
    fn leaves(&self, enclosure: usize, item: u64, kind: EndKind, axis: Option<V3>) -> String {
        let known = || {
            let e = self.prj.layout.enclosures.get(enclosure)?;
            let [_, x, y, out] = panel::face_frame(e, e.item(item)?.face);
            let axis = axis?;
            Some(panel::nearest_exit([dot(axis, x), dot(axis, y), dot(axis, out)]).code().to_string())
        };
        if kind == EndKind::Exact { known().unwrap_or_default() } else { String::new() }
    }

    /// The cable ducts and routing paths the wire runs through, from its first to its second end; none where it is not
    /// known whether these are all of them.
    fn runs_through(&self, w: &RoutedWire, route: Option<&RoutedItem>) -> Option<Vec<String>> {
        let (first, last) = (&w.door_routes.0, &w.door_routes.1);
        if first.iter().chain(last).any(|r| !r.space.is_empty()) {
            // Along a routing path on the door, which the route does not name.
            return None;
        }
        if !w.cable.is_empty() && w.bundled.is_none() {
            // A core runs with its cable, which is routed as a whole and not along the way of its cores.
            return None;
        }
        let door = |e: usize, r: &Option<panel::Route>| -> Vec<String> { r.iter().flat_map(|r| &r.runs).filter_map(|run| self.duct(e, run)).map(|d| d.0).collect() };
        let mut names = door(w.enclosure, first);
        names.extend(self.inside(w, route)?);
        // The second door route runs from its connection point to the hinge.
        names.extend(door(w.last_enclosure(), last).into_iter().rev());
        names.dedup();
        Some(names)
    }

    /// [`Ways::runs_through`] without the stretches on the doors.
    fn inside(&self, w: &RoutedWire, route: Option<&RoutedItem>) -> Option<Vec<String>> {
        let (points, runs): (Vec<V3>, Vec<(usize, DuctRun)>) = match (&w.bundled, route) {
            (Some(b), _) => (b.points.clone(), b.runs.clone()),
            (None, Some(it)) if !it.routed() => return None,
            (None, it) => (it.map(|it| self.along(w, it)).unwrap_or_default(), w.stretches().flat_map(|(e, r)| r.runs.iter().map(move |run| (e, *run))).collect()),
        };
        if points.is_empty() && w.stretches().any(|(_, r)| !r.space.is_empty()) {
            return None;
        }
        let mut found: Vec<(f32, String)> = runs.iter().filter_map(|(e, run)| self.duct(*e, run)).map(|(name, middle)| (place(&points, middle), name)).collect();
        if w.bundled.is_none() {
            let mut enclosures: Vec<usize> = w.stretches().map(|s| s.0).collect();
            enclosures.dedup();
            for e in enclosures {
                let enclosure = self.prj.layout.enclosures.get(e)?;
                for path in enclosure.paths.iter().filter(|p| self.may_use(w, p)) {
                    let line: Vec<V3> = path.points.iter().map(|q| add(*q, self.at[e])).collect();
                    // As near as the routing counts a route to the path.
                    let reach = (path.width / 2.0).max(self.prj.layout.routing.grid * 0.75) + 1.0;
                    found.extend(joins(&points, &line, reach).map(|at| (at, format!("path {} ({})", path.name, enclosure.name))));
                }
            }
        }
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        Some(found.into_iter().map(|f| f.1).collect())
    }

    /// The 3D route of the wire from its first to its second end: one to the door may run the other way.
    fn along(&self, w: &RoutedWire, it: &RoutedItem) -> Vec<V3> {
        let mut points = it.points.clone();
        let (Some(&start), Some(&end)) = (points.first(), points.last()) else { return points };
        let place = |e: usize, q: V3| add(q, self.at[e]);
        let turned = match w.terminals {
            (Some(a), _) => dist(start, place(w.enclosure, a)) > dist(end, place(w.enclosure, a)),
            (_, Some(b)) => dist(end, place(w.last_enclosure(), b)) > dist(start, place(w.last_enclosure(), b)),
            _ => false,
        };
        if turned {
            points.reverse();
        }
        points
    }

    fn may_use(&self, w: &RoutedWire, path: &RoutingPath) -> bool {
        !path.closed && path.kind.accepts(RouteKind::Wire) && (path.classes.is_empty() || path.classes.contains(&routing3d::class_of_net(self.prj, &w.net)))
    }

    /// The duct of a run with the place of its middle on its face, as it has no name, and the middle of the run in the layout.
    fn duct(&self, enclosure: usize, run: &DuctRun) -> Option<(String, V3)> {
        let e = self.prj.layout.enclosures.get(enclosure)?;
        let d = e.item(run.duct)?;
        let (c, along) = (d.center(), (run.from + run.to) / 2.0);
        let on_face = if d.horizontal() { [along, c.y, d.z + d.d / 2.0] } else { [c.x, along, d.z + d.d / 2.0] };
        let face = if d.face == panel::Face::Plate { String::new() } else { format!("{} ", d.face.key()) };
        Some((format!("duct {face}{:.0}/{:.0} ({})", c.x, c.y, e.name), add(panel::face_point(e, d.face, on_face), self.at[enclosure])))
    }
}

/// How far along the polyline the place next to `q` is.
fn place(points: &[V3], q: V3) -> f32 {
    let (mut run, mut nearest, mut at) = (0.0, f32::MAX, 0.0);
    for s in points.windows(2) {
        let way = sub(s[1], s[0]);
        let length = dist(s[0], s[1]);
        let on = if length > 0.0 { (dot(sub(q, s[0]), way) / length).clamp(0.0, length) } else { 0.0 };
        let far = dist_to_segment(q, s[0], s[1]);
        if far < nearest - 0.01 {
            (nearest, at) = (far, run + on);
        }
        run += length;
    }
    at
}

/// How far along the polyline it joins `line`, if it runs along it within `reach`: further than one that only crosses it
/// or turns beside it.
fn joins(points: &[V3], line: &[V3], reach: f32) -> Option<f32> {
    const STEP: f32 = 10.0;
    let (mut run, mut beside, mut first) = (0.0, 0.0, None);
    for s in points.windows(2) {
        let (way, length) = (sub(s[1], s[0]), dist(s[0], s[1]));
        let pieces = (length / STEP).ceil();
        for k in 0..pieces as usize {
            let at = (k as f32 + 0.5) / pieces;
            let q = add(s[0], scale(way, at));
            let along = |l: &[V3]| dist_to_segment(q, l[0], l[1]) <= reach && dot(norm(way), norm(sub(l[1], l[0]))).abs() > 0.7;
            if line.windows(2).any(along) {
                beside += length / pieces;
                first.get_or_insert(run + at * length);
            }
        }
        run += length;
    }
    let all: f32 = line.windows(2).map(|l| dist(l[0], l[1])).sum();
    first.filter(|_| beside >= (2.0 * reach).min(all / 2.0))
}

#[cfg(test)]
mod tests;
