//! The ordered list of routing rules ([`RouteRule`], roadmap 2.27) followed by the wires of
//! the panel wiring: which steps hold for a wire, by their priority, the way that keeps as
//! many of them as there is one for, and what is reported of the others.

use super::network::{class_of_net, Steps};
use super::{Face, ItemKind, Layout, RoutedWire};
use crate::issue::{Issue, Severity};
use crate::model::routing3d::{RouteKind, RouteRule, Take};
use crate::model::Project;
use openecraft_i18n::tr_fmt;
use std::collections::HashMap;

/// A step of a rule for one wire.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Step {
    /// Id of the rule.
    pub rule: u64,
    /// Which step of the rule, from 0.
    pub index: usize,
    pub take: Take,
    pub object: u64,
}

/// How the routing rules led a wire.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Ruled {
    /// Steps of rules hold for its way: it is laid through the cable ducts.
    pub led: bool,
    /// The steps that do not, with the rule that overrules them (`None`: there is no such way).
    pub skipped: Vec<(Step, Option<u64>)>,
}

impl Ruled {
    pub fn is_empty(&self) -> bool {
        !self.led && self.skipped.is_empty()
    }
}

/// The rules by the wire they apply to.
pub struct WireRules<'a> {
    of: HashMap<[&'a str; 2], Vec<&'a RouteRule>>,
}

/// The ends of a wire in one order, whichever is the source.
fn ends<'a>(a: &'a str, b: &'a str) -> [&'a str; 2] {
    if a <= b { [a, b] } else { [b, a] }
}

impl<'a> WireRules<'a> {
    pub fn new(rules: &'a [RouteRule]) -> WireRules<'a> {
        let mut of: HashMap<[&str; 2], Vec<&RouteRule>> = HashMap::new();
        for r in rules {
            if let Some((a, b)) = r.wire().as_str().split_once('|') {
                of.entry(ends(a, b)).or_default().push(r);
            }
        }
        WireRules { of }
    }

    pub fn applies(&self, from: &str, to: &str) -> bool {
        !self.of.is_empty() && self.of.contains_key(&ends(from, to))
    }

    /// The steps for the wire, those of the highest rule first; a rule written for the wire
    /// the other way round has its steps turned round too.
    pub fn steps(&self, from: &str, to: &str) -> Vec<Step> {
        if self.of.is_empty() {
            return Vec::new();
        }
        let mut out = Vec::new();
        for r in self.of.get(&ends(from, to)).into_iter().flatten() {
            let steps = r.steps.iter().enumerate().map(|(index, s)| Step { rule: r.id, index, take: s.take, object: s.object });
            if r.wire().as_str().split_once('|') == Some((from, to)) {
                out.extend(steps);
            } else {
                out.extend(steps.rev());
            }
        }
        out
    }
}

fn joined(steps: &[Step]) -> Steps {
    let of = |take: Take| steps.iter().filter(|s| s.take == take).map(|s| s.object).collect();
    Steps { through: of(Take::Through), avoid: of(Take::Avoid) }
}

/// The way `attempt` finds with as many of `steps` as there is one for, the first of them
/// before the later ones; `None` when no step holds. `usable`: the wire can be led at all.
pub fn follow<T>(steps: &[Step], usable: bool, attempt: impl Fn(&Steps) -> Option<T>) -> (Option<T>, Ruled) {
    let mut ruled = Ruled::default();
    if steps.is_empty() {
        return (None, ruled);
    }
    if !usable {
        ruled.skipped = steps.iter().map(|s| (*s, None)).collect();
        return (None, ruled);
    }
    let mut agreed: Vec<Step> = Vec::new();
    for s in steps {
        match agreed.iter().find(|h| h.object == s.object) {
            Some(h) if h.take != s.take => ruled.skipped.push((*s, Some(h.rule))),
            Some(_) => {}
            None => agreed.push(*s),
        }
    }
    let mut found = attempt(&joined(&agreed));
    if found.is_none() {
        let mut kept: Vec<Step> = Vec::new();
        for s in agreed {
            kept.push(s);
            match attempt(&joined(&kept)) {
                Some(way) => found = Some(way),
                None => {
                    kept.pop();
                    ruled.skipped.push((s, None));
                }
            }
        }
    }
    ruled.led = found.is_some();
    (found, ruled)
}

/// The duct or path `id`: its enclosure and how it is named in a message.
pub fn object_name(layout: &Layout, id: u64) -> Option<(usize, String)> {
    layout.enclosures.iter().enumerate().find_map(|(ei, e)| {
        if let Some(path) = e.paths.iter().find(|x| x.id == id) {
            return Some((ei, tr_fmt!("routing path {} ({})", path.name, e.name)));
        }
        e.items.iter().find(|i| i.id == id && i.kind == ItemKind::Duct).map(|d| {
            let c = d.center();
            (ei, tr_fmt!("cable duct at {} mm ({})", format!("{:.0} / {:.0}", c.x, c.y), e.name))
        })
    })
}

/// The problems of the routing rules: a rule whose wire is not laid, and each step that is
/// skipped, with the reason. Reads the project without its pages. `leads_inside`: what is
/// set by hand leads the wire in the cabinet (`routing3d::manual::rule_problems` gives it).
pub fn problems(prj: &Project, wiring: &[RoutedWire], leads_inside: &dyn Fn(&RoutedWire) -> bool) -> Vec<Issue> {
    let layout = &prj.layout;
    if layout.route_rules.is_empty() {
        return Vec::new();
    }
    let wires: HashMap<[&str; 2], &RoutedWire> = wiring.iter().map(|w| (ends(&w.from, &w.to), w)).collect();
    let number: HashMap<u64, usize> = layout.route_rules.iter().enumerate().map(|(n, r)| (r.id, n + 1)).collect();
    let mut out = Vec::new();
    for (n, r) in layout.route_rules.iter().enumerate() {
        let n = n + 1;
        let mut say = |issue: Issue, what: String| out.push(issue.about([r.id]).discriminated(what));
        let wire = r.wire().as_str().split_once('|').and_then(|(a, b)| wires.get(&ends(a, b)).copied());
        let label = r.wire().as_str().replace('|', " – ");
        match wire {
            None => say(crate::issue!(Severity::Warning, None, "Routing rule {}: the wire {} is not in the panel wiring", n, label), "wire".into()),
            Some(w) if !w.cable.is_empty() => {
                say(crate::issue!(Severity::Warning, None, "Routing rule {}: the wire {} is a core of the cable {}, which the rule does not lead", n, label, w.cable), "wire".into());
                continue;
            }
            // Not laid in the ducts at all: every step is skipped for that.
            Some(w) if !w.ruled.led && !r.steps.is_empty() && (w.on_door() && w.legs.is_empty() || runs_between_points(layout, (w.enclosure, w.last_enclosure()), w.items)) => {
                say(crate::issue!(Severity::Warning, None, "Routing rule {}: the wire {} is not laid through the cable ducts of the mounting plate, the rule does not lead it", n, label), "wire".into());
                continue;
            }
            Some(w) if w.ruled.led && leads_inside(w) => say(crate::issue!(Severity::Warning, None, "Routing rule {}: it leads the wire {}, whose control points are not used", n, label), "control points".into()),
            Some(_) => {}
        }
        for (index, s) in r.steps.iter().enumerate() {
            let step = index + 1;
            let what = format!("step {step}");
            let Some((ei, name)) = object_name(layout, s.object) else {
                say(crate::issue!(Severity::Warning, None, "Routing rule {}: the cable duct or routing path of step {} is gone, the step is skipped", n, step), what);
                continue;
            };
            let Some(w) = wire else { continue };
            let Some((_, by)) = w.ruled.skipped.iter().find(|(x, _)| x.rule == r.id && x.index == index) else { continue };
            let e = &layout.enclosures[ei];
            let path = e.paths.iter().find(|x| x.id == s.object);
            let issue = match (by.and_then(|id| number.get(&id)), s.take, path) {
                (Some(higher), ..) => crate::issue!(Severity::Info, None, "Routing rule {}: step {} is overruled by routing rule {}", n, step, higher),
                (_, Take::Avoid, _) => crate::issue!(Severity::Warning, None, "Routing rule {}: the wire {} finds no way that avoids the {}, step {} is skipped", n, label, name, step),
                (_, _, Some(x)) if x.closed => crate::issue!(Severity::Warning, None, "Routing rule {}: the {} is closed, step {} is skipped", n, name, step),
                (_, _, Some(x)) if !x.kind.accepts(RouteKind::Wire) || !(x.classes.is_empty() || x.classes.contains(&class_of_net(prj, &w.net))) => {
                    crate::issue!(Severity::Warning, None, "Routing rule {}: the {} does not admit the wire {}, step {} is skipped", n, name, label, step)
                }
                _ => crate::issue!(Severity::Warning, None, "Routing rule {}: the wire {} finds no way through the {}, step {} is skipped", n, label, name, step),
            };
            say(issue, what);
        }
    }
    out
}

/// The wire can be led through the ducts of the mounting plate: no core of a cable, not on
/// the door alone and not laid from connection point to connection point.
pub(super) fn can_be_led(layout: &Layout, cable: &str, enclosures: (usize, usize), items: (u64, u64), faces: (Face, Face)) -> bool {
    let door = faces == (Face::Door, Face::Door) && enclosures.0 == enclosures.1;
    cable.is_empty() && !door && !runs_between_points(layout, enclosures, items)
}

/// A wire between these enclosures and items is laid from connection point to connection point
/// (`routing3d::between_points`).
pub fn runs_between_points(layout: &Layout, enclosures: (usize, usize), items: (u64, u64)) -> bool {
    let open = |k: usize| layout.enclosures.get(k).is_some_and(|e| e.is_room() || !e.items.iter().any(|i| i.kind == ItemKind::Duct && i.face == Face::Plate));
    open(enclosures.0) || open(enclosures.1) || on_plane(layout, items)
}

/// One of the items is on a mounting plane.
pub fn on_plane(layout: &Layout, items: (u64, u64)) -> bool {
    let plane = |id: u64| layout.enclosures.iter().filter(|e| !e.planes.is_empty()).any(|e| e.item(id).is_some_and(|i| matches!(i.face, Face::Plane(..))));
    layout.enclosures.iter().any(|e| !e.planes.is_empty()) && (plane(items.0) || plane(items.1))
}

#[cfg(test)]
mod tests;
