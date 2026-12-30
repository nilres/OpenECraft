//! The enclosures. A panel page shows views beside each other: the cabinet, its door, the mounting plate. Parts lie in
//! the smallest view that holds them, and get their place in it.

use super::*;
use crate::project::{Item, ItemKind};
use openecraft_import::model::{Enclosure, Mounted, RoutingPath};

/// Height of the mounting surface over the back of a cabinet.
const SURFACE: f64 = 20.0;

fn holds(r: &Item, x: f64, y: f64) -> bool {
    r.at.0 - 1.0 <= x && x <= r.at.0 + r.width + 1.0 && r.at.1 - 1.0 <= y && y <= r.at.1 + r.height + 1.0
}

fn inside(t: &Item, r: &Item) -> bool {
    holds(r, t.at.0, t.at.1) && holds(r, t.at.0 + t.width, t.at.1 + t.height)
}

fn smallest<'a>(views: impl Iterator<Item = &'a Item>) -> Option<&'a Item> {
    views.reduce(|a, b| if b.width * b.height < a.width * a.height { b } else { a })
}

struct View<'a> {
    item: &'a Item,
    /// The enclosure it shows.
    of: usize,
}

impl Writer {
    pub(super) fn enclosures(&mut self) {
        let items = std::mem::take(&mut self.p.panel);
        let mut pages: Vec<i64> = Vec::new();
        for i in &items {
            if !pages.contains(&i.page) {
                pages.push(i.page);
            }
        }
        for page in pages {
            let own: Vec<&Item> = items.iter().filter(|i| i.page == page).collect();
            self.panel_page(page, &own);
        }
    }

    fn panel_page(&mut self, page: i64, items: &[&Item]) {
        let of = |kind: ItemKind| items.iter().copied().filter(move |i| i.kind == kind);
        let mut views: HashMap<i64, Vec<&Item>> = HashMap::new();
        for &t in items.iter().filter(|t| !matches!(t.kind, ItemKind::Cabinet | ItemKind::Door | ItemKind::Plate | ItemKind::Way)) {
            match smallest(of(ItemKind::Cabinet).chain(of(ItemKind::Door)).chain(of(ItemKind::Plate)).filter(|r| inside(t, r))) {
                Some(r) => views.entry(r.id).or_default().push(t),
                None => self.outside(t),
            }
        }
        let in_view = |r: &Item| views.get(&r.id).cloned().unwrap_or_default();
        let first = self.out.enclosures.len();
        let (mut cabinets, mut doors): (Vec<View>, Vec<View>) = (Vec::new(), Vec::new());
        for s in of(ItemKind::Cabinet) {
            let plate = smallest(of(ItemKind::Plate).filter(|p| inside(p, s)));
            let surface = plate.unwrap_or(s);
            let mut e = Enclosure {
                name: if s.tag.is_empty() { "WSCAD".into() } else { s.tag.clone() },
                kind: "Cabinet".into(),
                part: s.part.clone(),
                tag: s.tag.clone(),
                width: r2(s.width),
                height: r2(s.height),
                depth: r2(s.depth),
                plate_origin: Some([r2(surface.at.0 - s.at.0), r2(surface.at.1 - s.at.1), SURFACE]),
                plate_size: Some((r2(surface.width), r2(surface.height))),
                ..Default::default()
            };
            let mut parts = in_view(s);
            if let Some(p) = plate {
                // Behind the surface: what is mounted lies on it.
                e.parts.push(Mounted { kind: "MountingPlate".into(), width: r2(p.width), height: r2(p.height), depth: r2(p.depth), z: 0.0 - r2(p.depth), tag: p.tag.clone(), part: p.part.clone(), face: "Plate".into(), ..Default::default() });
                parts.extend(in_view(p));
            }
            self.mount(&mut e, &parts, surface, false);
            cabinets.push(View { item: s, of: self.out.enclosures.len() });
            self.out.enclosures.push(e);
        }
        for d in of(ItemKind::Door) {
            let near = |a: f64, b: f64| (a - b).abs() <= 0.1 * a.max(1.0);
            let fits: Vec<usize> = cabinets.iter().filter(|c| near(c.item.height, d.height) && near(c.item.width, d.width)).map(|c| c.of).collect();
            let target = match (&fits[..], &cabinets[..]) {
                ([one], _) => *one,
                (_, [only]) => only.of,
                _ => {
                    in_view(d).into_iter().for_each(|t| self.outside(t));
                    continue;
                }
            };
            let mut e = std::mem::take(&mut self.out.enclosures[target]);
            self.mount(&mut e, &in_view(d), d, true);
            if !d.tag.is_empty() {
                self.out.raw.insert(format!("wscad:door:{}", d.tag), json!({ "enclosure": e.name, "width": r2(d.width), "height": r2(d.height), "part": d.part, "name": d.name }));
            }
            self.out.enclosures[target] = e;
            doors.push(View { item: d, of: target });
        }
        for p in of(ItemKind::Plate).filter(|p| !of(ItemKind::Cabinet).any(|s| inside(p, s))) {
            let parts = in_view(p);
            let mut e = Enclosure {
                name: if p.tag.is_empty() { "WSCAD".into() } else { p.tag.clone() },
                kind: "Assembly".into(),
                part: p.part.clone(),
                tag: p.tag.clone(),
                width: r2(p.width),
                height: r2(p.height),
                depth: r2(parts.iter().map(|t| t.depth).fold(p.depth.max(1.0), f64::max)),
                ..Default::default()
            };
            self.mount(&mut e, &parts, p, false);
            self.out.enclosures.push(e);
        }
        for t in of(ItemKind::Way) {
            self.way(t, &cabinets, &doors, of(ItemKind::Plate).collect(), first);
        }
        self.laid_wires(page, &cabinets);
    }

    fn outside(&mut self, t: &Item) {
        let name = [&t.tag, &t.name].into_iter().find(|n| !n.is_empty()).cloned().unwrap_or_default();
        self.p.findings.entry("part of a panel page in no enclosure").or_default().push(name);
    }

    /// Puts parts on a surface. The source shows a door from inside, this program from outside.
    fn mount(&self, e: &mut Enclosure, parts: &[&Item], surface: &Item, door: bool) {
        let rails: Vec<&&Item> = parts.iter().filter(|t| t.kind == ItemKind::Rail).collect();
        for t in parts {
            let kind = match t.kind {
                ItemKind::Rail => "Rail",
                ItemKind::Duct => "Duct",
                ItemKind::Accessory => "Accessory",
                _ => "Device",
            };
            let x = t.at.0 - surface.at.0;
            let on = |r: &&&&Item| r.at.0 < t.at.0 + t.width && t.at.0 < r.at.0 + r.width && r.at.1 < t.at.1 + t.height && t.at.1 < r.at.1 + r.height;
            e.parts.push(Mounted {
                kind: kind.into(),
                at: at((if door { surface.width - x - t.width } else { x }, t.at.1 - surface.at.1)),
                width: r2(t.width),
                height: r2(t.height),
                depth: r2(t.depth),
                z: if kind == "Device" { r2(rails.iter().filter(on).map(|r| r.depth).fold(0.0, f64::max)) } else { 0.0 },
                tag: t.tag.clone(),
                face: if door { "Door" } else { "Plate" }.into(),
                terminal: if t.kind == ItemKind::Terminal { self.p.functions.get(t.id).map(|f| f.terminal.clone()).unwrap_or_default() } else { String::new() },
                part: t.part.clone(),
                ..Default::default()
            });
        }
    }

    /// A way for wires without a duct, from the upper left corner of the enclosure; it may lead from the plate to the
    /// door, each point in its view.
    fn way(&mut self, t: &Item, cabinets: &[View], doors: &[View], plates: Vec<&Item>, first: usize) {
        let place = |&[x, y, z]: &[f64; 3]| {
            if let Some(c) = cabinets.iter().find(|c| holds(c.item, x, y)) {
                return Some((c.of, [r2(x - c.item.at.0), r2(y - c.item.at.1), r2(SURFACE + z)]));
            }
            let d = doors.iter().find(|d| holds(d.item, x, y))?;
            Some((d.of, [r2(d.item.width - (x - d.item.at.0)), r2(y - d.item.at.1), r2((self.out.enclosures[d.of].depth - z).max(0.0))]))
        };
        let placed: Option<Vec<(usize, [f64; 3])>> = t.points.iter().map(place).collect();
        let mut found = placed.filter(|p| p.len() > 1 && p.iter().all(|q| q.0 == p[0].0)).map(|p| (p[0].0, p.into_iter().map(|q| q.1).collect::<Vec<_>>()));
        if found.is_none() {
            found = plates.iter().find(|p| t.points.iter().all(|q| holds(p, q[0], q[1]))).and_then(|p| {
                let of = self.out.enclosures[first..].iter().position(|e| e.tag == p.tag && e.kind == "Assembly")? + first;
                Some((of, t.points.iter().map(|q| [r2(q[0] - p.at.0), r2(q[1] - p.at.1), r2(q[2])]).collect()))
            }).filter(|_| t.points.len() > 1);
        }
        let Some((of, points)) = found else { return self.outside(t) };
        let name = [&t.tag, &t.name].into_iter().find(|n| !n.is_empty()).cloned().unwrap_or_else(|| t.id.to_string());
        self.out.enclosures[of].paths.push(RoutingPath { name, points, width: r2(if t.diameter == 0.0 { 20.0 } else { t.diameter }), kind: "Any".into(), ..Default::default() });
    }

    /// Wires laid in the source are kept as data: this program lays its wires itself.
    fn laid_wires(&mut self, page: i64, cabinets: &[View]) {
        for v in self.p.laid_wires.iter().filter(|v| v.page == page) {
            let cabinet = cabinets.iter().find(|c| !v.points.is_empty() && v.points.iter().all(|q| holds(c.item, q[0], q[1])));
            let (x, y, z) = cabinet.map_or((0.0, 0.0, 0.0), |c| (c.item.at.0, c.item.at.1, SURFACE));
            let end = |e: &Option<crate::project::WireEnd>| e.as_ref().map(|e| json!({ "device": e.tag, "pin": e.pin, "name": e.name, "door": e.on_door }));
            let wire = json!({
                "ends": [end(&v.ends[0]), end(&v.ends[1])], "length": r2(v.length), "cross_section": v.cross_section, "color": v.color, "type": v.kind, "number": v.number,
                "enclosure": cabinet.map(|c| &self.out.enclosures[c.of].name), "points": v.points.iter().map(|q| [r2(q[0] - x), r2(q[1] - y), r2(q[2] + z)]).collect::<Vec<_>>(),
            });
            let id = if v.id.is_empty() { format!("{}-{}", page, self.out.raw.len()) } else { v.id.clone() };
            self.out.raw.insert(format!("wscad:laid_wire:{id}"), wire);
        }
    }
}
