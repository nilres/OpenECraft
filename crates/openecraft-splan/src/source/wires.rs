//! The lines of the nets as wires of the page.

use openecraft_import::union::Groups;
use super::{r2, Scale, Writer, END};
use crate::analysis::geometry::*;
use crate::analysis::{overshoots, place, turns, Content, NEAR};
use crate::file::{Kind, Point, Sheet};
use openecraft_import::model::{LossKind, Page, Placement, Wire};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// The nets of all sheets, joined by names, grounds and the bridges of terminals.
pub(super) struct Nets {
    first: HashMap<(usize, usize), usize>,
    groups: Groups,
    names: HashMap<String, usize>,
}

impl Nets {
    pub(super) fn new(contents: &BTreeMap<usize, Content>) -> Nets {
        let all = contents.iter().flat_map(|(&s, c)| (0..c.nets.len()).map(move |n| (s, n)));
        let first: HashMap<_, _> = all.enumerate().map(|(i, n)| (n, i)).collect();
        let mut nets = Nets { groups: Groups::new(first.len()), first, names: HashMap::new() };
        for (&s, content) in contents {
            for (n, net) in content.nets.iter().enumerate() {
                net.ends.iter().for_each(|e| nets.name((s, n), &e.name));
            }
        }
        nets
    }

    pub(super) fn join(&mut self, a: (usize, usize), b: (usize, usize)) {
        self.groups.join(self.first[&a], self.first[&b]);
    }

    pub(super) fn name(&mut self, net: (usize, usize), name: &str) {
        let net = self.first[&net];
        let named = *self.names.entry(name.into()).or_insert(net);
        self.groups.join(named, net);
    }

    /// A line with a bend on a point of another net: the program joins there, the drawing does not.
    pub(super) fn touching(&mut self, contents: &BTreeMap<usize, Content>, loose: &HashSet<(usize, usize)>, w: &mut Writer) {
        let mut found = Vec::new();
        for (page, (&s, content)) in w.out.pages.iter().enumerate().filter_map(|(i, p)| Some((p, contents.get_key_value(&i)?))) {
            let mut at: BTreeMap<(i64, i64), BTreeSet<usize>> = BTreeMap::new();
            let mut add = |p: Point, net: usize| {
                at.entry(((p.0 * 100.0).round() as i64, (p.1 * 100.0).round() as i64)).or_default().insert(net);
            };
            let mut net = |n: usize| self.groups.root(self.first[&(s, n)]);
            let of_wire: HashMap<usize, usize> = content.nets.iter().enumerate().filter(|n| !loose.contains(&(s, n.0))).flat_map(|(n, net)| net.wires.iter().map(move |&w| (w, n))).collect();
            for wire in &page.wires {
                let object = wire.id.split(':').nth(1).and_then(|o| o.parse().ok()).and_then(|o: usize| of_wire.get(&o));
                if let Some(&n) = object {
                    wire.points.iter().for_each(|&p| add(p, net(n)));
                }
            }
            for placement in &page.placements {
                let component = placement.id.split_once(':').and_then(|(_, c)| c.parse::<usize>().ok());
                let (Some(c), Some(d)) = (component.and_then(|c| content.components.get(c)), w.out.definitions.get(&placement.definition)) else { continue };
                for (pin, drawn) in c.pins.iter().zip(&d.pins) {
                    add((placement.at.0 + drawn.at.0, placement.at.1 + drawn.at.1), net(pin.net));
                }
            }
            found.extend(at.into_iter().filter(|p| p.1.len() > 1).map(|(p, _)| format!("{}: {:.0}/{:.0} mm", s + 1, p.0 as f64 / 100.0, p.1 as f64 / 100.0)));
        }
        for place in found {
            w.find(LossKind::Different, "line with a bend on a point of another net, joined there although the drawing does not", place);
        }
    }
}

impl Writer {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn wires(&mut self, page: &mut Page, sheet: &Sheet, content: &Content, number: usize, scale: Scale, loose: &HashSet<(usize, usize)>, of_frame: &HashSet<usize>) {
        let nets = || content.nets.iter().enumerate().filter(|n| !loose.contains(&(number, n.0))).map(|n| n.1);
        let wires: Vec<usize> = nets().flat_map(|n| n.wires.iter().copied()).collect();
        let line = |w: usize| sheet.objects[w].points.as_slice();
        let dots: Vec<Point> = sheet.objects.iter().enumerate().filter(|(i, o)| o.kind == Kind::Dot && !of_frame.contains(i)).map(|(_, o)| o.points[0]).collect();
        let mut junctions: Vec<Point> = Vec::new();
        for &w in &wires {
            let points = line(w);
            let last = points.len() - 1;
            // The connection points it meets, by the index of its own point.
            let pins: BTreeMap<usize, Point> = [0, last]
                .into_iter()
                .chain(turns(points))
                .filter_map(|k| {
                    let c = content.component_at(points[k])?;
                    Some((k, scale.at(content.components[c].pins[content.pin_at(c, points[k])?].at)))
                })
                .collect();
            let mut path: Vec<Point> = points.iter().map(|&p| scale.at(p)).collect();
            let o = &sheet.objects[w];
            for (k, before, arrow) in [(0, 1.min(last), o.arrow_start), (last, last.saturating_sub(1), o.arrow_end)] {
                let end = points[k];
                for &other in wires.iter().filter(|&&other| other != w) {
                    if let Some((a, b)) = segments(line(other)).find(|&(a, b)| distance(end, a, b) <= NEAR) {
                        let on = foot(end, a, b);
                        if pins.contains_key(&k) {
                            junctions.push(scale.at(end));
                        } else {
                            path[k] = scale.at(on);
                            junctions.push(path[k]);
                            if !dots.iter().any(|&d| length(on, d) <= 2.0 * NEAR) {
                                self.find(LossKind::Note, "wire that ends on another one without a solder point, joined", format!("{}: {}", number + 1, place(on)));
                            }
                        }
                        break;
                    }
                    if !arrow && !pins.contains_key(&k) {
                        junctions.extend(overshoots(end, points[before], line(other)).filter_map(|(a, b)| meet(end, points[before], a, b)).map(|p| scale.at(p)));
                    }
                }
            }
            let mut pieces = Vec::new();
            let mut piece: Vec<Point> = pins.get(&0).copied().filter(|p| *p != path[0]).into_iter().chain([path[0]]).collect();
            for (k, &p) in path.iter().enumerate().skip(1) {
                piece.push(p);
                if let Some(&pin) = pins.get(&k) {
                    if p != pin {
                        piece.push(pin);
                    }
                    pieces.push(std::mem::replace(&mut piece, vec![pin]));
                }
            }
            if piece.len() >= 2 {
                pieces.push(piece);
            }
            page.wires.extend(pieces.into_iter().enumerate().map(|(n, points)| Wire { id: format!("{}:{w}:{n}", number + 1), points, ..Default::default() }));
        }
        for dot in dots {
            let on: Vec<(usize, (Point, Point))> = wires.iter().flat_map(|&w| segments(line(w)).map(move |s| (w, s))).filter(|(_, s)| distance(dot, s.0, s.1) <= NEAR).collect();
            let Some(&(w, (a, b))) = on.first() else { continue };
            let other = on.iter().find(|o| o.0 != w).and_then(|&(_, (c, d))| meet(a, b, c, d)).filter(|&p| length(p, dot) <= 2.0 * NEAR);
            junctions.push(scale.at(other.unwrap_or_else(|| foot(dot, a, b))));
        }
        junctions.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        junctions.dedup();
        page.junctions = junctions;
        for end in nets().flat_map(|n| &n.ends) {
            let at = scale.at(end.at);
            let mut placement = Placement { id: format!("{}:end:{}:{}/{}", number + 1, end.name, r2(at.0), r2(at.1)), definition: END.into(), at, label: end.name.clone(), ..Default::default() };
            if end.text.is_none() {
                placement.source.insert("import.added".into(), "label".into());
                self.find(LossKind::Different, "wire at a collecting line, named by line and number", format!("{}: {}", number + 1, end.name));
            }
            page.placements.push(placement);
        }
    }
}
