//! The floor plans of an `.epr` file as buildings of the layout: a sheet whose drawing
//! closes rooms in with devices in them becomes a level with these rooms, their doors
//! and the devices on their walls and ceilings, and the page of the sheet the
//! installation plan of that level. The page is drawn from the rooms, so that what is
//! moved in the layout moves on the page.

use super::super::plan::{self, Found};
use super::*;
use crate::installation;
use crate::panel::{self, buildings, Face, ItemKind, Opening, SitePlace, Swing};

/// Scale of a floor plan that names none: 1 : 50.
const DEFAULT_SCALE: f32 = 50.0;
/// The widest opening without a door between two ends of walls, in mm of the building.
const OPENING: f32 = 2500.0;
/// How far beside a wall a door may be drawn, in mm of the building.
const NEAR: f32 = 50.0;
/// How far in front of its wall a device is put: drawings stack their symbols, so
/// that a symbol does not lie where its device hangs.
const AT_WALL: f32 = 60.0;
/// The part of the room installation that stands for fixed equipment of another kind.
const CONNECTION_BOX: &str = "GEN.CONN-BOX-UP";

/// The parts of the room installation the symbols of the old library stand for:
/// symbol (also the start of its name), variant (empty: any other), part.
const PARTS: [(&str, &str, &str); 19] = [
    ("Steckdose", "CEE", "GEN.SOCKET-CEE-16-5P"),
    ("Steckdose", "", "GEN.SOCKET-F-UP"),
    ("Schaltersymbole", "Wechselschalter", "GEN.SW-2WAY-UP"),
    ("Schaltersymbole", "Serienschalter", "GEN.SW-SERIES-UP"),
    ("Schaltersymbole", "Jalousieschalter", "GEN.SW-BLIND-UP"),
    ("Schaltersymbole", "Dimmer", "GEN.DIM-LED-UP"),
    ("Schaltersymbole", "", "GEN.SW-ONOFF-UP"),
    ("Lampensymbole", "Wandleuchte", "GEN.LAMP-WALL-LED"),
    ("Lampensymbole", "Wand-Einbauleuchte", "GEN.LAMP-WALL-LED"),
    ("Lampensymbole", "Decken-Einbauleuchte", "GEN.LAMP-DOWNLIGHT-LED"),
    ("Lampensymbole", "Strahler", "GEN.LAMP-DOWNLIGHT-LED"),
    ("Lampensymbole", "", "GEN.LAMP-CEILING-LED"),
    ("Rauchwarnmelder", "", "GEN.SMOKE-ALARM"),
    ("Mediensteckdose", "", "GEN.DATA-RJ45-2X-UP"),
    ("Taster", "", "GEN.PB-NO-UP"),
    ("Klingeltaster", "", "GEN.PB-NO-UP"),
    ("Thermostat", "", "GEN.RTR-UP"),
    ("Verteilerbox", "", "GEN.JBOX-UP"),
    ("Abzweigdose", "", "GEN.JBOX-UP"),
];

/// A floor plan sheet: what its drawing holds and its scale 1 : n.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct FloorPlan {
    pub found: Found,
    pub scale: f32,
}

/// The part that stands for a symbol in a room, and whether it is of its kind.
fn part_for(symbol: &str, variant: &str) -> (&'static str, bool) {
    let known = PARTS.iter().find(|(name, v, _)| symbol.starts_with(name) && (v.is_empty() || *v == variant));
    known.map_or((CONNECTION_BOX, false), |(_, _, part)| (part, true))
}

/// The scale a text of the sheet names, as in `M 1:50`.
fn named_scale(sh: &Sheet) -> Option<f32> {
    sh.drawings.iter().filter(|d| d.record.kind == kind::TEXT).find_map(|d| {
        let text: Vec<char> = d.text.chars().filter(|c| !c.is_whitespace()).collect();
        (0..text.len()).find_map(|i| {
            let alone = text[i] == '1' && text.get(i + 1) == Some(&':') && (i == 0 || !text[i - 1].is_ascii_digit());
            let digits: String = text.iter().skip(i + 2).take_while(|c| c.is_ascii_digit()).collect();
            alone.then(|| digits.parse::<f32>().ok()).flatten().filter(|n| (5.0..=1000.0).contains(n))
        })
    })
}

/// The rooms and doors in the drawing of a sheet, in mm on its paper.
fn drawn_plan(sh: &Sheet, gap: f32) -> Found {
    let at = |q: Pt| [mm(q).x, mm(q).y];
    let mut lines = Vec::new();
    let mut curves = Vec::new();
    let mut names = Vec::new();
    for d in &sh.drawings {
        let r = &d.record;
        match r.kind {
            kind::LINE => lines.push((at(r.pts[0]), at(r.pts[1]))),
            kind::QUAD if !r.filled => lines.extend((0..4).map(|i| (at(r.pts[i]), at(r.pts[(i + 1) % 4])))),
            kind::CURVE => curves.push(r.pts.map(at)),
            kind::TEXT => {
                let (a, b) = (at(r.pts[0]), at(r.pts[1]));
                names.push(([(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0], d.text.clone()));
            }
            _ => {}
        }
    }
    plan::find(&lines, &curves, &names, gap)
}

/// A floor plan of a file before it is imported: the sheet as the user knows it and
/// how many rooms, doors and devices in rooms its drawing holds.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::epr) struct Seen {
    pub sheet: String,
    pub rooms: usize,
    pub doors: usize,
    pub devices: usize,
}

/// The floor plans among the sheets of a file.
pub(in crate::epr) fn floor_plans(file: &File) -> Vec<Seen> {
    let mut c = Converter::new(file, Options { rooms: true, ..Default::default() });
    c.find_plans();
    let seen = |((pi, si), plan): (&(usize, usize), &FloorPlan)| {
        let sh = &file.plants[*pi].sheets[*si];
        let in_room = |pl: &&Placed| plan.found.rooms.iter().any(|r| panel::inside_outline(&r.outline, [mm(pl.pos).x, mm(pl.pos).y]));
        let devices = sh.placed.iter().filter(|pl| !tag_of(pl, sh).is_empty()).filter(in_room).count();
        Seen { sheet: sheet_label(file, *pi, sh), rooms: plan.found.rooms.len(), doors: plan.found.doors.len(), devices }
    };
    c.plans.iter().map(seen).collect()
}

/// How far a point is from a wall.
fn beside(w: &panel::Wall, q: [f32; 2]) -> f32 {
    let d = [w.b[0] - w.a[0], w.b[1] - w.a[1]];
    let l = d[0] * d[0] + d[1] * d[1];
    let t = if l > 0.0 { (((q[0] - w.a[0]) * d[0] + (q[1] - w.a[1]) * d[1]) / l).clamp(0.0, 1.0) } else { 0.0 };
    ((q[0] - w.a[0] - d[0] * t).powi(2) + (q[1] - w.a[1] - d[1] * t).powi(2)).sqrt()
}

/// A room that was made: its index, its rear left corner and its outline in the floor
/// plan of the building.
struct Made {
    room: usize,
    lo: [f32; 2],
    outline: Vec<[f32; 2]>,
}

impl Made {
    fn local(&self, q: [f32; 2]) -> [f32; 2] {
        [q[0] - self.lo[0], q[1] - self.lo[1]]
    }
}

impl Converter<'_> {
    /// Finds the floor plans among the sheets: schematic sheets without wires whose
    /// drawing closes a named room in that holds a device.
    pub(super) fn find_plans(&mut self) {
        let file = self.file;
        for (pi, plant) in file.plants.iter().enumerate() {
            for (si, sh) in plant.sheets.iter().enumerate() {
                let wired = !sh.wires.is_empty() || sh.objects.iter().any(|o| o.kind == object::TERMINAL || o.kind == object::BUSBAR);
                if sh.kind != sheet::SCHEMATIC || wired {
                    continue;
                }
                let scale = if self.options.plan_scale >= 1.0 { self.options.plan_scale } else { named_scale(sh).unwrap_or(DEFAULT_SCALE) };
                let found = drawn_plan(sh, OPENING / scale);
                let in_room = |pl: &Placed| found.rooms.iter().any(|r| panel::inside_outline(&r.outline, [mm(pl.pos).x, mm(pl.pos).y]));
                if sh.placed.iter().any(|pl| !tag_of(pl, sh).is_empty() && in_room(pl)) {
                    self.plans.insert((pi, si), FloorPlan { found, scale });
                }
            }
        }
    }

    /// The names of the levels of a plant: those of its floor plan sheets without the
    /// words they all start with (`Installationsplan EG` and `… OG`: `EG`, `OG`).
    fn level_name(&self, at: (usize, usize)) -> String {
        let sheets = &self.file.plants[at.0].sheets;
        let name = |si: usize| sheets[si].name.split_whitespace().collect::<Vec<_>>();
        let own = name(at.1);
        let others: Vec<Vec<&str>> = self.plans.keys().filter(|k| k.0 == at.0 && k.1 != at.1).map(|k| name(k.1)).collect();
        let shared = (0..own.len()).take_while(|i| !others.is_empty() && others.iter().all(|o| o.get(*i) == own.get(*i))).count();
        let shared = if shared < own.len() && others.iter().all(|o| shared < o.len()) { shared } else { 0 };
        own[shared..].join(" ")
    }

    /// A location designation of a room that is free: from its name in the drawing.
    fn room_name(&self, text: &str) -> String {
        let base = slug(text).to_uppercase();
        if base.is_empty() {
            return panel::free_name(&self.prj.layout, "+ROOM");
        }
        let layout = &self.prj.layout;
        let taken = |name: &str| layout.enclosures.iter().any(|e| e.name == name) || layout.buildings.iter().any(|b| b.name == name);
        let mut name = format!("+{base}");
        let mut n = 2;
        while taken(&name) {
            name = format!("+{base}{n}");
            n += 1;
        }
        name
    }

    /// The building of a plant and the point of the paper its floor plan starts at,
    /// the same for all its sheets, so that the levels stand above each other.
    fn building(&mut self, pi: usize) -> Option<(usize, [f32; 2], bool)> {
        if let Some((bi, origin)) = self.buildings.get(&pi) {
            return Some((*bi, *origin, false));
        }
        let corners: Vec<[f32; 2]> = self.plans.iter().filter(|(k, _)| k.0 == pi).flat_map(|(_, f)| f.found.rooms.iter().flat_map(|r| r.outline.clone())).collect();
        let origin = panel::bounds(&corners).0;
        let name = panel::free_name(&self.prj.layout, "+B");
        let bi = buildings::add_building(&mut self.prj, &name).ok()?;
        self.prj.layout.buildings[bi].description = self.file.plants[pi].name.trim().to_string();
        self.buildings.insert(pi, (bi, origin));
        Some((bi, origin, true))
    }

    /// The level of a floor plan sheet with its rooms, doors and devices, the scale
    /// of the sheet and the width and depth of its rooms; nothing for another sheet.
    pub(super) fn level(&mut self, at: (usize, usize), page: &Page) -> Option<(u64, f32, [f32; 2])> {
        let plan = self.plans.get(&at)?.clone();
        let file = self.file;
        let sh = &file.plants[at.0].sheets[at.1];
        let (bi, origin, first) = self.building(at.0)?;
        let name = self.level_name(at);
        let free = Some(name.as_str()).filter(|n| !n.is_empty() && !self.prj.layout.buildings[bi].levels.iter().any(|l| l.name == *n));
        let level = if first {
            let id = self.prj.layout.buildings[bi].levels[0].id;
            buildings::set_level(&mut self.prj, bi, id, free, None, None).ok()?;
            id
        } else {
            buildings::add_level(&mut self.prj, bi, free, None, None).ok()?
        };
        let n = plan.scale;
        let to = |q: [f32; 2]| [((q[0] - origin[0]) * n).round(), ((q[1] - origin[1]) * n).round()];
        let height = buildings::room_height_on(&self.prj.layout, level);
        let mut made: Vec<Made> = Vec::new();
        for r in &plan.found.rooms {
            let outline: Vec<[f32; 2]> = r.outline.iter().map(|q| to(*q)).collect();
            let lo = panel::bounds(&outline).0;
            let local: Vec<[f32; 2]> = outline.iter().map(|q| [q[0] - lo[0], q[1] - lo[1]]).collect();
            let name = self.room_name(&r.name);
            let mut e = panel::new_room(&mut self.prj, &name, 1000.0, 1000.0, height);
            if panel::set_outline(&mut e, &local).is_err() {
                self.lost += 1;
                continue;
            }
            self.prj.layout.enclosures.push(e);
            let room = self.prj.layout.enclosures.len() - 1;
            if buildings::set_room_level(&mut self.prj, room, Some(level), Some(SitePlace { x: lo[0], z: lo[1], angle: 0.0 })).is_err() {
                self.prj.layout.enclosures.pop();
                self.lost += 1;
                continue;
            }
            // The name of the drawing describes the location.
            self.prj.structures.entries.push(Entry { aspect: Aspect::Location, id: name.trim_start_matches('+').to_string(), description: r.name.clone() });
            self.squared += usize::from(r.squared);
            made.push(Made { room, lo, outline });
        }
        for d in &plan.found.doors {
            self.door(&made, to(d.hinge), to(d.closed), to(d.open));
        }
        let site = self.prj.layout.buildings[bi].site;
        for pl in &sh.placed {
            let entered = tag_of(pl, sh);
            let Some(sym) = self.symbols.get(&pl.symbol).copied().filter(|_| !entered.is_empty()) else { continue };
            let q = to([mm(pl.pos).x, mm(pl.pos).y]);
            // In its room, else on the outside of the nearest one.
            let near = |m: &&Made| {
                let e = &self.prj.layout.enclosures[m.room];
                panel::walls(e).iter().map(|w| beside(w, m.local(q))).fold(f32::INFINITY, f32::min)
            };
            let inside = made.iter().find(|m| panel::inside_outline(&m.outline, q));
            let Some(m) = inside.or_else(|| made.iter().min_by(|a, b| near(a).total_cmp(&near(b))).filter(|m| near(m) <= installation::WALL_REACH)) else {
                self.lost += 1;
                continue;
            };
            let room = m.room;
            let variant = usize::try_from(pl.variant).ok().and_then(|i| sym.variants.get(i)).map_or("", String::as_str);
            let (part, known) = part_for(sym.name.trim(), variant.trim());
            // What hangs on a wall: in front of the nearest one, on its side of it.
            let ceiling = installation::take_part(&mut self.prj, part).is_some_and(|x| installation::on_ceiling(&x));
            let wall = panel::walls(&self.prj.layout.enclosures[room]).into_iter().min_by(|a, b| beside(a, m.local(q)).total_cmp(&beside(b, m.local(q))));
            let q = match wall.filter(|_| !ceiling) {
                Some(w) => {
                    let (l, d) = (m.local(q), w.dir());
                    let along = ((l[0] - w.a[0]) * d[0] + (l[1] - w.a[1]) * d[1]).clamp(0.0, w.length());
                    let off = if inside.is_some() { AT_WALL } else { -AT_WALL };
                    [m.lo[0] + w.a[0] + d[0] * along + w.normal[0] * off, m.lo[1] + w.a[1] + d[1] * along + w.normal[1] * off]
                }
                None => q,
            };
            let Ok(item) = installation::place_at(&mut self.prj, room, part, [site.x + q[0], site.z + q[1]], None) else {
                self.lost += 1;
                continue;
            };
            if !known {
                self.boxes.insert(sym.name.trim().to_string());
            }
            let tag = structure::complete_at(page, mm(pl.pos), &entered);
            self.name_device(room, item, &tag, part, pl);
        }
        let corners: Vec<[f32; 2]> = made.iter().flat_map(|m| m.outline.clone()).collect();
        let (lo, hi) = panel::bounds(&corners);
        Some((level, n, [hi[0] - lo[0], hi[1] - lo[1]]))
    }

    /// A door in the wall of a room it lies in: of the room it opens into, else of
    /// the other one.
    fn door(&mut self, made: &[Made], hinge: [f32; 2], closed: [f32; 2], open: [f32; 2]) {
        let mut best: Option<(bool, usize, usize)> = None;
        for (mi, m) in made.iter().enumerate() {
            let e = &self.prj.layout.enclosures[m.room];
            for (wi, w) in panel::walls(e).iter().enumerate() {
                if beside(w, m.local(hinge)) <= NEAR && beside(w, m.local(closed)) <= NEAR {
                    let o = m.local(open);
                    let into = (o[0] - w.a[0]) * w.normal[0] + (o[1] - w.a[1]) * w.normal[1] > 0.0;
                    if best.is_none_or(|b| into && !b.0) {
                        best = Some((into, mi, wi));
                    }
                }
            }
        }
        let Some((into, mi, wi)) = best else {
            self.lost += 1;
            return;
        };
        let m = &made[mi];
        let w = panel::walls(&self.prj.layout.enclosures[m.room])[wi];
        // Along the wall from its left end seen from inside.
        let (start, right) = (w.start(), w.right());
        let along = |q: [f32; 2]| (q[0] - start[0]) * right[0] + (q[1] - start[1]) * right[1];
        let (xh, xc) = (along(m.local(hinge)), along(m.local(closed)));
        let size = ((xh - xc).abs().round(), panel::DOOR_SIZE.1);
        let Ok(id) = panel::add_opening(&mut self.prj, m.room, Opening::Door, Face::Wall(wi as u16), Some(xh.min(xc).max(0.0)), Some(size), None) else {
            self.lost += 1;
            return;
        };
        let swing = match (xh <= xc, into) {
            (true, true) => Swing::LeftIn,
            (false, true) => Swing::RightIn,
            (true, false) => Swing::LeftOut,
            (false, false) => Swing::RightOut,
        };
        let _ = panel::set_opening(&mut self.prj, m.room, id, Some(swing), None, None, None);
    }

    /// The item of a room is the device with this tag, with what the placed symbol
    /// says about it. A tag drawn several times names the first of its items.
    fn name_device(&mut self, room: usize, item: u64, tag: &str, part: &str, pl: &Placed) {
        if self.prj.layout.find_device(tag).is_none() {
            if let Some(it) = self.prj.layout.enclosures[room].items.iter_mut().find(|i| i.id == item) {
                it.kind = ItemKind::Device;
                it.tag = tag.to_string();
            }
        }
        let own = self.file.parts.iter().find(|q| pl.part != 0 && q.id == pl.part).map(part_number);
        let device = self.prj.devices.entry(tag.to_string()).or_default();
        match own {
            Some(number) if !device.parts.iter().any(|r| r.number == number) => device.parts.push(PartRef { number, ..Default::default() }),
            None if device.parts.is_empty() => device.parts.push(PartRef { number: part.to_string(), ..Default::default() }),
            _ => {}
        }
        if device.description.is_empty() {
            device.description = pl.function.trim().to_string();
        }
        if !pl.value.trim().is_empty() {
            device.values.entry("device.technical".into()).or_insert_with(|| pl.value.trim().to_string());
        }
    }
}

#[cfg(test)]
mod tests;
