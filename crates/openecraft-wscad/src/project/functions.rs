//! The symbols of the pages and their roles in the devices.

use super::pages::structure;
use super::*;
use crate::graphics::{self, kind, moved, number, plc_address, points, text_of, value};
use std::cmp::Ordering;

fn duty(kind: i64) -> Duty {
    match kind {
        2 | 7 => Duty::Main,
        3 | 5 | 8 => Duty::Auxiliary,
        TERMINAL => Duty::Terminal,
        6 => Duty::Graphic,
        SOCKET | PLUG => Duty::Connector,
        SHIELD => Duty::Shield,
        ARROW => Duty::Reference,
        CARD => Duty::PlcCard,
        CHANNEL => Duty::PlcChannel,
        CORE => Duty::CableCore,
        _ => Duty::Standard,
    }
}

pub(super) fn property<'a>(e: &'a Element, id: &str) -> Option<&'a Element> {
    e.children.iter().find(|p| p.name == "P" && p.attr("id") == Some(id))
}

/// The symbols of a page, with those inside them that are devices of their own.
fn with_inner<'a>(sl: &'a Element, own: &dyn Fn(&Element) -> bool, out: &mut Vec<&'a Element>) {
    out.push(sl);
    for inner in sl.children("SL").filter(|s| own(s)) {
        with_inner(inner, own, out);
    }
}

impl Reader<'_> {
    pub(super) fn functions(&mut self) {
        let mut pages = std::mem::take(&mut self.p.pages);
        for page in &mut pages {
            if let Some(e) = self.xml.remove(&page.id) {
                self.functions_of(page, &e);
                self.xml.insert(page.id, e);
            }
        }
        self.p.pages = pages;
    }

    fn functions_of(&mut self, page: &mut Page, e: &Element) {
        let own = structure(&page.function, &page.location);
        let id = |s: &Element| number(s.attr("hid"), 0.0) as i64;
        let mut wiring = Wiring::default();
        let mut found = Vec::new();
        for sl in e.children("SL") {
            with_inner(sl, &|s| self.symbols.get(id(s)).is_some(), &mut found);
        }
        for sl in found {
            let at = (number(sl.attr("x"), 0.0), number(sl.attr("y"), 0.0));
            let pins = graphics::pins(sl);
            let on_page = |p: &Pin| (at.0 + p.at.0, at.1 + p.at.1);
            let draw = |sl: &Element, at: Point, left_out: &mut Counts, to: &mut Vec<Shape>| {
                let shapes = graphics::symbol_shapes(sl, left_out).into_iter().chain(graphics::symbol_texts(sl, &own));
                to.extend(shapes.map(|s| moved(s, at.0, at.1)));
            };
            // The image of the contacts of a coil: at a place of its own on the page.
            for inner in sl.children("SL").filter(|s| self.symbols.get(id(s)).is_none()) {
                draw(inner, (number(inner.attr("x"), 0.0), number(inner.attr("y"), 0.0)), &mut page.left_out, &mut page.shapes);
            }
            let (shown, hid) = (kind(sl).0, id(sl));
            if shown == 10 && hid == 0 {
                wiring.connector(&pins.iter().map(|p| (on_page(p), p.direction)).collect::<Vec<_>>());
                continue;
            }
            // A property of the line under it, such as its number: at the connection.
            if shown == 23 {
                continue;
            }
            let Some(symbol) = self.symbols.get(hid) else {
                draw(sl, at, &mut page.left_out, &mut page.shapes);
                continue;
            };
            let f = self.function(symbol, sl, page, pins, at, &own);
            for p in &f.pins {
                wiring.pin((f.at.0 + p.at.0, f.at.1 + p.at.1), p.direction);
            }
            if f.kind == CHANNEL && f.duty != Duty::Panel && f.plc_point.is_none() {
                self.find("PLC channel without a kind", if f.tag.is_empty() { format!("symbol {hid}") } else { f.tag.clone() });
            }
            self.p.functions.put(f);
        }
        wiring.finish();
        for line in e.children("CN").filter(|l| matches!(l.attr("type"), None | Some("" | "BrL"))) {
            for pl in line.children("polyline") {
                wiring.line(&points(pl.attr("points")));
            }
        }
        self.p.wiring.insert(page.id, wiring);
    }

    fn function(&self, symbol: &Symbol, sl: &Element, page: &mut Page, pins: Vec<Pin>, at: Point, own: &str) -> Function {
        let panel = page.kind == PageKind::Panel || (161..=174).contains(&symbol.kind);
        let shown = |id: &str| value(property(sl, id), "");
        let line = |id: &str| shown(id).trim().replace('\n', " ");
        let owned = |t: &str| Some(t.to_owned()).filter(|t| !t.is_empty());
        let prop = |n: i64| self.property(symbol.center, n);
        let addresses = || sl.descendants("P").into_iter().filter(|p| p.attr("type") == Some("WSPlcChannelAddress"));
        // Without a name of its own a tag is only the place of the symbol.
        let tag = if symbol.own.trim().is_empty() { String::new() } else { symbol.tag.clone() };
        let name = property(sl, "ReferenzName").and_then(|p| p.attr("val")).and_then(owned).unwrap_or_else(|| text_of(property(sl, "BtName")));
        let rows = self.pins.get(&symbol.id).map_or(&[][..], Vec::as_slice);
        let mut f = Function {
            id: symbol.id,
            page: page.id,
            kind: symbol.kind,
            duty: if panel { Duty::Panel } else { duty(symbol.kind) },
            at,
            shapes: graphics::symbol_shapes(sl, &mut page.left_out),
            texts: graphics::symbol_texts(sl, own),
            contact: matches!(symbol.kind, 3 | 5 | 8).then(|| contact(&name, &pins)).flatten(),
            text: shown("Funktionstext").replace('\n', " "),
            parts: Vec::new(),
            terminal: String::new(),
            wire_name: owned(&shown("Leitungsname")).unwrap_or_else(|| prop(WIRE_NAME).to_owned()),
            cross_reference: sl.children("QV").find_map(|q| property(q, "QV")).and_then(|p| p.attr("val")).unwrap_or("").into(),
            plc_address: addresses().map(|p| plc_address(p.attr("val").unwrap_or(""))).find(|a| !a.is_empty()).unwrap_or_default(),
            name,
            part: line("Artikel"),
            manufacturer: line("Hersteller"),
            designation: line("BtName"),
            plc_point: None,
            plc_cpu: symbol.kind == CARD && property(sl, "PLCIsCPU").and_then(|p| p.attr("val")) == Some("True"),
            plc_text: if symbol.kind == CARD { prop(DESIGNATION).trim().into() } else { String::new() },
            plc_comment: String::new(),
            level: String::new(),
            level_in_name: None,
            bridges: Vec::new(),
            unnamed: BTreeSet::new(),
            plug: None,
            origin_moved: None,
            tag,
            pins,
        };
        match symbol.kind {
            CHANNEL => {
                f.plc_point = plc_point(addresses().next().and_then(|p| p.attr("val")).unwrap_or(""), prop(CHANNEL_DIRECTION), prop(DESIGNATION));
                // The column of a channel in the overview and in references counts from this point.
                if let (Some(x), Some(y), false) = (symbol.at.0, symbol.at.1, panel) {
                    move_origin(&mut f, (x, y));
                }
            }
            TERMINAL => {
                f.terminal = owned(prop(TERMINAL_NUMBER).trim()).or_else(|| f.pins.iter().map(|p| p.number.clone()).find(|n| !n.is_empty())).unwrap_or_default();
                f.level = prop(LEVEL).into();
            }
            _ if !panel => f.bridges = both_sides(&f.tag, &f.pins, rows),
            _ => {}
        }
        f
    }

    /// One main function for each device: a coil, a busbar or a PLC card before other symbols. The other symbols
    /// become auxiliary functions.
    pub(super) fn duties(&mut self) {
        let page_at: HashMap<i64, usize> = self.p.pages.iter().enumerate().map(|(i, p)| (p.id, i)).collect();
        let mut devices: Vec<(String, Vec<i64>)> = Vec::new();
        let mut place: HashMap<String, usize> = HashMap::new();
        for f in self.p.functions.iter().filter(|f| !f.tag.is_empty() && matches!(f.duty, Duty::Main | Duty::Auxiliary | Duty::Standard | Duty::PlcCard | Duty::Connector | Duty::Shield)) {
            let i = *place.entry(f.tag.clone()).or_insert_with(|| {
                devices.push((f.tag.clone(), Vec::new()));
                devices.len() - 1
            });
            devices[i].1.push(f.id);
        }
        for (tag, mut ids) in devices {
            let functions = &self.p.functions;
            let of = |id: &i64| functions.get(*id).unwrap();
            ids.sort_by(|a, b| {
                let key = |f: &Function| (page_at.get(&f.page).copied().unwrap_or(0), f.at.1, f.at.0);
                key(of(a)).partial_cmp(&key(of(b))).unwrap_or(Ordering::Equal)
            });
            let first = |wanted: &dyn Fn(&Function) -> bool| ids.iter().copied().find(|id| wanted(of(id)));
            let main = first(&|f| matches!(f.kind, 2 | 7 | CARD)).or_else(|| first(&|f| matches!(f.duty, Duty::Standard | Duty::Connector))).or_else(|| first(&|f| f.duty == Duty::Shield));
            for id in ids {
                let f = self.p.functions.get_mut(id).unwrap();
                f.duty = match f.duty {
                    _ if Some(id) == main && f.kind == CARD => Duty::PlcCard,
                    d @ (Duty::Connector | Duty::Shield) if Some(id) == main => d,
                    _ if Some(id) == main => Duty::Main,
                    d @ (Duty::Connector | Duty::Shield | Duty::PlcCard | Duty::Main) if main.is_none() => d,
                    _ => Duty::Auxiliary,
                };
            }
            if main.is_none() {
                self.find("device without a main function", tag);
            }
        }
        for f in self.p.functions.iter_mut().filter(|f| f.duty == Duty::Standard) {
            f.duty = Duty::Main;
        }
        for f in self.p.functions.iter().filter(|f| !f.tag.is_empty() && matches!(f.duty, Duty::Main | Duty::PlcCard | Duty::Connector)) {
            let d = self.p.devices.entry(f.tag.clone()).or_default();
            if d.description.is_empty() {
                d.description = if f.designation.is_empty() { f.text.clone() } else { f.designation.clone() };
            }
        }
    }

    /// The comment of a PLC channel: the first one of its symbol, German where there is one.
    pub(super) fn channel_comments(&mut self) -> Result<(), String> {
        let table = self.table("StringArray")?;
        let mut comments: HashMap<i64, String> = HashMap::new();
        for r in rows(&table).filter(|r| r.int("Type") == Some(CHANNEL_COMMENT) && r.int("StringID") == Some(1)) {
            let (id, text) = (r.int("ID").unwrap_or(0), r.text("Text").trim().to_owned());
            if !text.is_empty() && (r.text("Language").eq_ignore_ascii_case("DE") || !comments.contains_key(&id)) {
                comments.insert(id, text);
            }
        }
        for f in self.p.functions.iter_mut().filter(|f| f.kind == CHANNEL) {
            if let Some(c) = self.symbols.get(f.id).and_then(|s| comments.get(&s.center)) {
                f.plc_comment = c.clone();
            }
        }
        Ok(())
    }

    /// Socket and plug of one tag and contact are plugged together, as the program lists them. Not where there are
    /// several of a kind: the project would join them all.
    pub(super) fn plugs(&mut self) {
        let mut contacts: BTreeMap<(String, String), Vec<(i64, i64)>> = BTreeMap::new();
        let mut open = Vec::new();
        for f in self.p.functions.iter().filter(|f| matches!(f.kind, SOCKET | PLUG) && !f.tag.is_empty()) {
            let [pin] = &f.pins[..] else {
                open.push(f.tag.clone());
                continue;
            };
            let contact = Some(squeeze(&color(&pin.number))).filter(|c| !c.is_empty()).unwrap_or_else(|| squeeze(&pin.name));
            if !contact.is_empty() {
                contacts.entry((f.tag.clone(), contact)).or_default().push((f.id, f.kind));
            }
        }
        for ((tag, contact), halves) in contacts {
            let mut kinds: Vec<i64> = halves.iter().map(|h| h.1).collect();
            kinds.sort_unstable();
            if halves.len() == 1 || kinds == [SOCKET, PLUG] {
                for (id, kind) in halves {
                    self.p.functions.get_mut(id).unwrap().plug = Some((kind == PLUG, contact.clone()));
                }
            } else {
                open.push(format!("{tag} {contact}"));
            }
        }
        for place in open {
            self.find("plug not joined", place);
        }
    }

    /// Points the program shows at several symbols of one function: a busbar and its outgoing points, a device in the
    /// diagram and in an overview. Points of one name within one symbol only stay apart.
    pub(super) fn families(&mut self) {
        let mut groups: BTreeMap<(String, i64, String), Vec<Node>> = BTreeMap::new();
        for f in self.p.functions.iter() {
            if f.tag.is_empty() || f.plug.is_some() || matches!(f.duty, Duty::Reference | Duty::CableCore | Duty::Graphic | Duty::Panel | Duty::Terminal) {
                continue;
            }
            let Some(c) = self.centers.get(self.center_of(f.id)) else { continue };
            let family = if self.centers.get(c.parent).is_some() { c.parent } else { c.id };
            for (i, p) in f.pins.iter().enumerate() {
                let name = pin_name(p);
                if !name.is_empty() {
                    groups.entry((f.tag.clone(), family, name)).or_default().push((f.id, i));
                }
            }
        }
        self.p.families = groups.into_iter().filter(|(_, nodes)| distinct(nodes.iter().map(|n| n.0)) > 1).map(|((tag, center, name), mut nodes)| {
            nodes.sort_unstable();
            let one = distinct(nodes.iter().map(|n| self.center_of(n.0))) == 1;
            let bar = |n: &Node| {
                let below = self.centers.get(self.center_of(n.0)).is_some_and(|c| self.centers.get(c.parent).is_some());
                matches!((self.p.functions.get(n.0).map(|f| f.kind), below), (Some(7), false) | (Some(8), true))
            };
            Family { tag, center, name, direct: one || nodes.iter().all(bar), nodes }
        }).collect();
    }

    /// A point without a name is called by its number. Where another symbol of the device has a point of this name, it
    /// stays without one: the project would join them.
    pub(super) fn unnamed_pins(&mut self) {
        let mut devices: HashMap<&str, Vec<(i64, Vec<String>)>> = HashMap::new();
        for f in self.p.functions.iter().filter(|f| !f.tag.is_empty() && !matches!(f.duty, Duty::Reference | Duty::CableCore | Duty::Graphic | Duty::Panel | Duty::Terminal)) {
            devices.entry(&f.tag).or_default().push((f.id, pin_names(&f.pins, &BTreeSet::new())));
        }
        let mut unnamed = Vec::new();
        for names in devices.values() {
            for (id, own) in names {
                let pins = &self.p.functions.get(*id).unwrap().pins;
                for (i, _) in pins.iter().enumerate().filter(|(_, p)| p.number.trim().is_empty() && p.name.trim().is_empty()) {
                    if names.iter().any(|(other, n)| other != id && n.contains(&own[i])) {
                        unnamed.push((*id, i));
                    }
                }
            }
        }
        for (id, i) in unnamed {
            self.p.functions.get_mut(id).unwrap().unnamed.insert(i);
        }
    }
}

/// Make, break or changeover contact: by the name of its symbol, else by the numbers of its points (EN 60947).
pub(super) fn contact(name: &str, pins: &[Pin]) -> Option<Contact> {
    let n = name.to_lowercase();
    let word = |w: &str| n.split(|c: char| !c.is_alphanumeric() && c != '_').any(|t| t == w);
    if n.ends_with("-o") || n.ends_with("_o") || n.contains("öffner") || word("nc") {
        return Some(Contact::Break);
    }
    if n.ends_with("-s") || n.contains("schlie") || word("no") {
        return Some(Contact::Make);
    }
    if n.contains("wechsl") || n.ends_with("-w") {
        return Some(Contact::Changeover);
    }
    let ends: BTreeSet<char> = pins.iter().filter_map(|p| p.number.chars().last()).filter(char::is_ascii_digit).collect();
    match ends.into_iter().collect::<String>().as_str() {
        "34" => Some(Contact::Make),
        "12" => Some(Contact::Break),
        "124" => Some(Contact::Changeover),
        _ => None,
    }
}

/// Digital or analog by the address, which counts bits or not; input or output by the property, else by the text.
pub(super) fn plc_point(address: &str, direction: &str, text: &str) -> Option<&'static str> {
    let digital = match address.split("#|#").nth(1) {
        Some("True") => true,
        Some("False") => false,
        _ => return None,
    };
    let text = text.to_lowercase();
    let input = match direction {
        "332" => true,
        "333" => false,
        _ if text.contains("eingang") || text.contains("input") => true,
        _ if text.contains("ausgang") || text.contains("output") => false,
        _ => return None,
    };
    Some(match (digital, input) {
        (true, true) => "digital_input",
        (true, false) => "digital_output",
        (false, true) => "analog_input",
        (false, false) => "analog_output",
    })
}

fn move_origin(f: &mut Function, to: Point) {
    let (dx, dy) = (to.0 - f.at.0, to.1 - f.at.1);
    if dx.abs() < 0.001 && dy.abs() < 0.001 {
        return;
    }
    f.at = to;
    for p in &mut f.pins {
        p.at = (p.at.0 - dx, p.at.1 - dy);
    }
    for shapes in [&mut f.shapes, &mut f.texts] {
        *shapes = std::mem::take(shapes).into_iter().map(|s| moved(s, -dx, -dy)).collect();
    }
    f.origin_moved = Some((dx, dy));
}

/// The point of the page file at the place of one of the database, where there is one only.
fn pin_at(pins: &[Pin], row: &PinRow) -> Option<usize> {
    let mut at = pins.iter().enumerate().filter(|(_, p)| near(p.at, (row.0, row.1))).map(|(i, _)| i);
    at.next().filter(|_| at.next().is_none())
}

/// Two points of one name, one internal and one external, are both sides of one point. Of connection parts only
/// (letter X): input and output of a power supply may have one name too.
pub(super) fn both_sides(tag: &str, pins: &[Pin], rows: &[PinRow]) -> Vec<(usize, usize)> {
    let letter = tag.rsplit('-').next().unwrap_or("").trim_start_matches(|c: char| c.is_ascii_digit()).chars().next();
    if !letter.is_some_and(|c| c.eq_ignore_ascii_case(&'x')) {
        return Vec::new();
    }
    let side: HashMap<usize, bool> = rows.iter().filter_map(|r| Some((pin_at(pins, r)?, r.2?))).collect();
    let mut names: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (i, p) in pins.iter().enumerate().filter(|(_, p)| !pin_name(p).is_empty()) {
        names.entry(pin_name(p)).or_default().push(i);
    }
    let mut out: Vec<(usize, usize)> = names.into_values().filter_map(|n| match n[..] {
        [a, b] if side.get(&a)? != side.get(&b)? => Some((a, b)),
        _ => None,
    }).collect();
    out.sort_unstable();
    out
}
