//! Lines and what joins without one, and the drawing of GRAFCET charts.

use openecraft_import::union::Union;
use super::*;
use crate::bends::{self, Contact, Line};
use crate::file::points;
use crate::grafcet;
use openecraft_import::model::{Shape, Wire};

fn medium(kind: &str) -> Option<String> {
    match kind {
        "hydraulic" => Some("HydraulicOil".into()),
        "pneumatic" => Some("CompressedAir".into()),
        _ => None,
    }
}

/// The way of a line from `a` to `b`; the file has it relative to its start. `None`: it cannot be read.
fn way(c: Object, a: Point, b: Point, scale: f64) -> Option<Vec<Point>> {
    let written = points(c.e.attr("points").unwrap_or(""))?;
    let inner = written.get(1..written.len().saturating_sub(1)).unwrap_or(&[]);
    Some(std::iter::once(a).chain(inner.iter().map(|p| round((a.0 + p.0 * scale, a.1 + p.1 * scale)))).chain([b]).collect())
}

impl<'a> Reader<'a, '_> {
    pub(super) fn lines(&mut self) {
        let index: HashMap<&str, usize> = self.parts.iter().enumerate().map(|(i, p)| (p.o.id(), i)).collect();
        let mut nets: Union<(usize, usize)> = Union::default();
        let mut drawn: Vec<((usize, usize), Line)> = Vec::new();
        let connects: Vec<Object> = self.circuit.named("connect").collect();
        for c in connects {
            let end = |name: &str| {
                let (id, pin) = c.e.attr(name)?.split_once('.')?;
                let i = *index.get(id)?;
                let key = self.parts[i].o.key(pin);
                Some((i, self.parts[i].pins.iter().rposition(|p| p.key == key)?))
            };
            let of_chart = |name: &str| c.e.attr(name).and_then(|e| e.split_once('.')).is_some_and(|(id, _)| self.circuit.objects.iter().any(|o| o.id() == id && o.reference().starts_with("Grafcet.")));
            let (Some(a), Some(b)) = (end("con1"), end("con2")) else {
                if !(of_chart("con1") && of_chart("con2")) {
                    self.report.find(LossKind::Missing, "line with an end at no connection point taken over", c.id().into());
                }
                continue;
            };
            nets.join(a, b);
            let (p, q) = (&self.parts[a.0], &self.parts[b.0]);
            if p.page != q.page {
                self.report.find(LossKind::Missing, "line between two sheets", c.id().into());
                continue;
            }
            let (from, to) = (&p.pins[a.1], &q.pins[b.1]);
            let points = way(c, from.at, to.at, self.sheets.of(p.o).scale).unwrap_or_else(|| {
                self.report.find(LossKind::Different, "way of a line that cannot be read, drawn straight", c.id().into());
                vec![from.at, to.at]
            });
            let wires = &mut self.out.pages[p.page].wires;
            drawn.push((a, Line { net: 0, page: p.page, index: wires.len(), points: points.clone() }));
            wires.push(Wire { id: c.id().into(), points, medium: medium(from.kind).or(medium(to.kind)), ..Default::default() });
        }
        for (i, p) in self.parts.iter().enumerate().filter(|p| p.1.is_junction() || p.1.is_terminal()) {
            (1..p.pins.len()).for_each(|k| nets.join((i, 0), (i, k)));
        }
        self.plugged(&mut nets);
        let mut named: HashMap<&str, (usize, usize)> = HashMap::new();
        for (i, p) in self.parts.iter().enumerate().filter(|p| p.1.is_potential()) {
            (0..p.pins.len()).for_each(|k| nets.join(*named.entry(&p.potential).or_insert((i, k)), (i, k)));
        }
        self.part_nets(&mut nets, drawn);
    }

    /// Parts put on each other are joined without a line. A line without length shows
    /// it between fluid ones.
    fn plugged(&mut self, nets: &mut Union<(usize, usize)>) {
        type Place = (usize, (i64, i64));
        let mut places: BTreeMap<Place, Vec<(usize, usize)>> = BTreeMap::new();
        for (i, p) in self.parts.iter().enumerate() {
            for (k, q) in p.pins.iter().enumerate() {
                places.entry((p.page, fine(q.at))).or_default().push((i, k));
            }
        }
        for ((page, _), all) in places {
            let (i, k) = all[0];
            let first = &self.parts[i].pins[k];
            for &(j, l) in all.iter().skip(1).filter(|o| o.0 != i) {
                let pin = &self.parts[j].pins[l];
                if (first.is_fluid() || pin.is_fluid()) && first.kind != pin.kind {
                    let place = format!("{}: {}, {}", page + 1, self.parts[i].name(k), self.parts[j].name(l));
                    self.report.find(LossKind::Different, "points of different kinds on each other, joined there although the circuit does not", place);
                    continue;
                }
                let joined = nets.root((i, k)) == nets.root((j, l));
                nets.join((i, k), (j, l));
                if first.is_fluid() && !joined {
                    let wires = &mut self.out.pages[page].wires;
                    let id = format!("plugged-{}", wires.len() + 1);
                    wires.push(Wire { id, points: vec![first.at; 2], medium: medium(first.kind), source: BTreeMap::from([("import.plugged".to_string(), "1".into())]), ..Default::default() });
                }
            }
        }
    }

    /// Moves bends off the points of other nets and reports where nets still meet.
    fn part_nets(&mut self, nets: &mut Union<(usize, usize)>, drawn: Vec<((usize, usize), Line)>) {
        let mut contacts = Vec::new();
        let mut names: HashMap<usize, BTreeSet<String>> = HashMap::new();
        for (i, p) in self.parts.iter().enumerate() {
            for (k, q) in p.pins.iter().enumerate() {
                let net = nets.root((i, k));
                contacts.push(Contact { net, page: p.page, at: q.at, beside: p.is_junction() || p.is_potential() });
                if p.is_device() || p.is_terminal() {
                    names.entry(net).or_default().insert(if p.is_terminal() { format!("{}:{}", p.tag, p.potential) } else { p.name(k) });
                }
            }
        }
        let mut lines: Vec<Line> = drawn.into_iter().map(|(a, l)| Line { net: nets.root(a), ..l }).collect();
        for n in 0..lines.len() {
            if let Some((from, to)) = bends::part(n, &mut lines, &contacts) {
                let l = &lines[n];
                self.out.pages[l.page].wires[l.index].points.clone_from(&l.points);
                let place = format!("{}: {:.1}/{:.1} -> {:.1}/{:.1} mm", l.page + 1, from.0, from.1, to.0, to.1);
                self.report.find(LossKind::Different, "bend on a point of another net, moved: the project would join them", place);
            }
        }
        let name = |net: usize| names.get(&net).map_or_else(|| "line".into(), |n| n.iter().take(4).cloned().collect::<Vec<_>>().join(", "));
        let mut found: BTreeMap<(usize, (i64, i64)), &Line> = BTreeMap::new();
        for l in &lines {
            for q in bends::meetings(l, &lines, &contacts) {
                found.entry((l.page, fine(q))).or_insert(l);
            }
        }
        for ((page, at), l) in found {
            let place = format!("{}: {:.1}/{:.1} mm, {}", page + 1, at.0 as f64 / 100.0, at.1 as f64 / 100.0, name(l.net));
            self.report.find(LossKind::Different, "line on a point of another net, joined there although the circuit does not", place);
        }
    }

    /// A chart as a drawing, its structure as data.
    pub(super) fn grafcet(&mut self) {
        let objects: Vec<Object> = self.circuit.objects.iter().copied().filter(|o| o.reference().starts_with("Grafcet.")).collect();
        if objects.is_empty() {
            return;
        }
        let mut all: Vec<(Object, Vec<grafcet::Pin>)> = Vec::new();
        let mut ends: HashMap<(&str, Key), (usize, Point)> = HashMap::new();
        for &o in &objects {
            let (turn, middle, sheet) = (Turn::new(o), center(o.e), self.sheets.of(o));
            let own: HashMap<Key, &str> = o.e.children("connector").filter_map(|c| c.attr("ident")).map(|n| (o.key(n), n)).collect();
            let mut pins = Vec::new();
            if let Some(symbol) = self.circuit.symbol(o) {
                for c in symbol.connectors().iter().filter(|c| c.kind() == "grafcet") {
                    let key = (symbol.layers[c.layer].name, c.id());
                    let q = turn.point(c.at);
                    let at = round(sheet.at((middle.0 + q.0, middle.1 + q.1)));
                    ends.insert((o.id(), key), (sheet.page, at));
                    let name = [c.designation(), own.get(&key).copied().unwrap_or("")].into_iter().find(|n| !n.is_empty()).unwrap_or(c.id());
                    pins.push(grafcet::Pin { key, name, at: (sheet.page, fine(at).0, fine(at).1) });
                }
            }
            all.push((o, pins));
        }
        let line = |points: Vec<Point>| Shape { kind: "Polyline".into(), points, width: LINE, ..Default::default() };
        for (o, pins) in &all {
            let sheet = self.sheets.of(*o);
            let page = &mut self.out.pages[sheet.page];
            let (a, b) = (round(sheet.at(file::corner(o.e))), round(sheet.at(far(o.e))));
            match o.reference() {
                "Grafcet.Step" | "Grafcet.Action" | "Grafcet.SubGrafcet" => {
                    page.shapes.push(Shape { kind: "Rect".into(), points: vec![a, b], width: LINE, ..Default::default() });
                    if o.value("flags").split_whitespace().any(|f| f == "initial") {
                        page.shapes.push(Shape { kind: "Rect".into(), points: vec![round((a.0 + 0.8, a.1 + 0.8)), round((b.0 - 0.8, b.1 - 0.8))], width: LINE, ..Default::default() });
                    }
                }
                "Grafcet.Transition" => {
                    let of = |name: &str| pins.iter().find(|p| p.name == name).map(|p| (p.at.1 as f64 / 100.0, p.at.2 as f64 / 100.0));
                    if let (Some(p), Some(q)) = (of("GC_T_in"), of("GC_T_out")) {
                        let c = ((p.0 + q.0) / 2.0, (p.1 + q.1) / 2.0);
                        page.shapes.push(line(vec![p, q]));
                        page.shapes.push(line(vec![round((c.0 - 2.0, c.1)), round((c.0 + 2.0, c.1))]));
                    }
                }
                "Grafcet.SyncRule" => {
                    let y = (a.1 + b.1) / 2.0;
                    page.shapes.extend([-0.4, 0.4].map(|d| line(vec![round((a.0, y + d)), round((b.0, y + d))])));
                }
                _ => {}
            }
            let tag = value_at(o.e, "dki-data/designation");
            let action = if o.reference() == "Grafcet.Action" { o.value("var") } else { "" };
            let number = if o.reference() == "Grafcet.Step" { o.value("name") } else { "" };
            let texts = [if number.is_empty() && !tag.starts_with('?') { tag } else { number }, action, o.value("condition"), o.value("label")];
            let text = texts.into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ");
            if !text.is_empty() {
                let middle = o.reference() == "Grafcet.Transition";
                let at = if middle { let c = sheet.at(center(o.e)); (pins.first().map_or(c.0, |p| p.at.1 as f64 / 100.0) + 3.0, c.1 + 1.1) } else { (a.0 + 0.8, b.1 - 1.0) };
                page.texts.push(Text { at: round(at), text, size: 2.2, ..Default::default() });
            }
        }
        for c in self.circuit.named("connect") {
            let end = |name: &str| {
                let (id, pin) = c.e.attr(name)?.split_once('.')?;
                let o = objects.iter().find(|o| o.id() == id)?;
                Some((*o, *ends.get(&(id, o.key(pin)))?))
            };
            if let (Some((o, (page, a))), Some((_, (_, b)))) = (end("con1"), end("con2")) {
                self.out.pages[page].shapes.push(line(way(c, a, b, self.sheets.of(o).scale).unwrap_or(vec![a, b])));
            }
        }
        let Some(chart) = grafcet::chart(&self.circuit, &all) else {
            self.report.count(LossKind::GraphicOnly, "GRAFCET without a step", objects.len());
            return;
        };
        let place = format!("{} steps, {} transitions, {} actions", chart.steps, chart.transitions, chart.actions);
        self.report.add(LossKind::GraphicOnly, "GRAFCET: the project has none, it is drawn and its structure kept with the project as data", objects.len(), place);
        for (what, count) in chart.open {
            self.report.count(LossKind::Note, &format!("GRAFCET: {what}"), count);
        }
        self.out.raw.insert("fluidsim.grafcet".into(), chart.data);
    }
}
