//! What the project holds beside its sheets: devices, terminal strips, cables, potentials, PLC hardware, enclosures.

use super::frames::property;
use super::pages::{named, values};
use super::{Writer, INTERRUPTION};
use crate::model::{Cable as Line, Definition, Enclosure as Cabinet, Function, Graphic, Pin, Strip};
use crate::symbols::{round, symbol};
use openecraft_core::model::{Cable, DeviceData, Project, StripData};
use openecraft_core::symbols::FieldKind;
use openecraft_parts::PartRef;
use serde::de::DeserializeOwned;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// A record of the project from its stored form.
fn record<T: DeserializeOwned>(what: &str, v: Value) -> Result<T, String> {
    serde_json::from_value(v).map_err(|e| format!("{what}: {e}"))
}

/// A quantity as the source writes it.
enum Quantity {
    Of(u32),
    Missing,
    Unreadable,
}

fn quantity(v: &Value) -> Quantity {
    let number = match v {
        Value::Null => return Quantity::Missing,
        Value::String(s) if s.trim().is_empty() => return Quantity::Missing,
        Value::String(s) => s.trim().replace(',', ".").parse::<f64>().ok(),
        v => v.as_f64(),
    };
    match number {
        Some(n) if n >= 0.0 && n.fract() == 0.0 && n <= f64::from(u32::MAX) => Quantity::Of(n as u32),
        _ => Quantity::Unreadable,
    }
}

fn part(number: &str, count: u32, total: bool) -> PartRef {
    PartRef { number: number.into(), count, total: total || count == 0, ..Default::default() }
}

/// Numbers by their value, else text.
fn natural(s: &str) -> Vec<(u8, u64, String)> {
    let mut out: Vec<(u8, u64, String)> = Vec::new();
    for c in s.chars() {
        let digit = c.is_ascii_digit();
        match out.last_mut() {
            Some((kind, _, text)) if (*kind == 0) == digit => text.extend(c.to_lowercase()),
            _ => out.push((u8::from(!digit), 0, c.to_lowercase().collect())),
        }
    }
    for (kind, value, text) in &mut out {
        if *kind == 0 {
            *value = std::mem::take(text).parse().unwrap_or(u64::MAX);
        }
    }
    out
}

impl Writer<'_> {
    pub(super) fn records(&mut self) -> Result<Project, String> {
        let src = self.src;
        let devices = self.devices();
        let strips = self.strips();
        let cables = src.cables.iter().map(|(tag, c)| self.cable(tag, c)).collect::<Vec<_>>();
        let mut info: BTreeMap<String, String> = src.info.iter().map(|(k, v)| property(k, v)).collect();
        let mut prj = Project { devices: devices.into_iter().collect(), strips: strips.into_iter().collect(), cables, ..Default::default() };
        prj.info.name = src.name.clone();
        for (key, field) in [("description", &mut prj.info.description), ("company", &mut prj.info.company), ("creator", &mut prj.info.creator), ("date", &mut prj.info.date), ("revision", &mut prj.info.revision)] {
            *field = info.remove(&format!("project.{key}")).unwrap_or_default();
        }
        // The size of a text of a source is the height of its capitals.
        info.insert(openecraft_core::model::ISO_TEXT_HEIGHTS.into(), "true".into());
        prj.info.properties = info;
        for (number, v) in &src.parts {
            prj.parts.push(record(number, v.clone())?);
        }
        for v in &src.potentials {
            prj.potentials.push(record("potential", v.clone())?);
        }
        let named_potentials: BTreeSet<&str> = src.connections.iter().map(|c| c.potential.as_str()).filter(|n| !n.is_empty()).collect();
        for name in named_potentials {
            if !prj.potentials.iter().any(|q| q.name == name) {
                prj.potentials.push(record("potential", json!({ "name": name }))?);
            }
        }
        if !src.forms.is_null() {
            prj.forms = record("forms", src.forms.clone())?;
        }
        for v in &src.report_blocks {
            prj.report_blocks.push(record("report block", v.clone())?);
        }
        let frames = self.frames()?;
        prj.forms.frames.extend(frames);
        if !src.default_frame.is_empty() {
            prj.forms.default_frame = src.default_frame.clone();
        }
        let shown = self.shown_properties();
        if !shown.is_empty() {
            prj.property_db = record("properties", json!({ "properties": shown }))?;
        }
        if !src.xref.is_null() {
            prj.xref = record("xref", src.xref.clone())?;
        }
        if !src.fluid.is_null() {
            prj.fluid = record("fluid", src.fluid.clone())?;
        }
        prj.simulation.program = src.program.clone();
        prj.plc_cards = src.plc_cards.iter().map(|(tag, v)| Ok((tag.clone(), record(tag, v.clone())?))).collect::<Result<BTreeMap<_, _>, String>>()?.into_iter().collect();
        if !src.languages.is_null() {
            prj.languages = record("languages", src.languages.clone())?;
        }
        // A station which only its cards name is one all the same: what kind it is the source does not say.
        let mut stations = src.stations.clone();
        let on_cards: BTreeSet<&str> = src.plc_cards.values().filter_map(|c| c["station"].as_str()).filter(|n| !n.is_empty()).collect();
        for name in on_cards {
            if !src.stations.iter().any(|s| s["name"] == name) {
                stations.push(json!({ "id": self.id(), "name": name, "kind": "Other" }));
            }
        }
        if !stations.is_empty() {
            prj.plc = record("plc", json!({ "stations": stations }))?;
        }
        if src.large_junction_points {
            prj.wire_settings.tee = named("LargeDot").unwrap_or_default();
        }
        self.structures(&mut prj)?;
        let layers: BTreeSet<&String> = src.pages.iter().flat_map(|q| &q.texts).map(|t| &t.layer).filter(|l| !l.is_empty()).collect();
        for name in layers {
            prj.layers.push(record("layer", json!({ "name": name, "visible": true, "print": true }))?);
        }
        for cabinet in &src.enclosures {
            let v = self.enclosure(cabinet);
            prj.layout.enclosures.push(record(&cabinet.name, v)?);
        }
        // The cores with data of their own and the shields come last: they need ids too.
        for (cable, (tag, line)) in prj.cables.iter_mut().zip(&src.cables) {
            let v = self.build(line);
            if let Some(rows) = v.get("core_rows") {
                cable.core_rows = record(tag, rows.clone())?;
            }
            if let Some(shields) = v.get("shields") {
                cable.shields = record(tag, shields.clone())?;
            }
        }
        self.lost_data();
        for (what, kept) in std::mem::take(&mut self.kept) {
            prj.import_sources.insert(what.into(), Value::Object(kept).into());
        }
        prj.import_sources.extend(src.raw.iter().map(|(k, v)| (k.clone(), v.clone().into())));
        let library = format!("Import {}", src.format);
        let mut symbols: Vec<_> = src.definitions.values().map(|d| symbol(d, &library)).collect();
        if self.uses_interruption {
            symbols.push(symbol(&interruption(), &library));
        }
        *prj.symbols = symbols;
        let sheets = self.sheets()?;
        prj.forms.frames.extend(sheets);
        // No source names material for labels: an own one would be in the parts list.
        let labels = &mut prj.marking;
        for material in [&mut labels.device_material, &mut labels.door_material, &mut labels.terminal_material, &mut labels.wire_material, &mut labels.cable_material] {
            material.clear();
        }
        prj.pages = std::mem::take(&mut self.pages).into_iter().collect();
        prj.next_id = self.next_id;
        Ok(prj)
    }

    /// The data of connections no wire carries, and the parts of no device.
    fn lost_data(&mut self) {
        for (why, c) in std::mem::take(&mut self.without_wire) {
            let data = [("color", &c.color), ("cross_section", &c.cross_section), ("cable", &c.cable), ("core", &c.core), ("wire_type", &c.wire_type), ("number", &c.number), ("potential", &c.potential)];
            let mut kept: Map<String, Value> = data.into_iter().filter(|(_, v)| !v.trim().is_empty()).map(|(k, v)| (k.into(), v.trim().into())).collect();
            kept.insert("reason".into(), why.into());
            kept.insert("page".into(), c.page.as_str().into());
            let ends = [&c.a, &c.b].into_iter().filter_map(|n| {
                let &(page, i) = self.symbol_of.get(n.0.as_str())?;
                Some(json!({ "symbol": self.pages[page].symbols[i].id, "pin": n.1 + 1 }))
            });
            kept.insert("ends".into(), ends.collect());
            self.keep("connections_without_wire", &c.id, kept.into());
        }
        for (i, q) in self.src.loose_parts.iter().enumerate() {
            self.keep("parts_without_device", &(i + 1).to_string(), json!(q));
        }
    }

    fn devices(&mut self) -> BTreeMap<String, DeviceData> {
        let src = self.src;
        let mut out: BTreeMap<String, DeviceData> = BTreeMap::new();
        for (tag, d) in &src.devices {
            let mut data = DeviceData { description: d.description.clone(), values: values(&d.values, &d.values), ..Default::default() };
            for (number, count) in &d.parts {
                let total = d.totals.contains(number);
                match self.pieces(tag, number, &[count]) {
                    Some(n) => data.parts.push(part(number, n, total)),
                    None => continue,
                }
            }
            out.insert(tag.clone(), data);
        }
        // The parts at the placements. Where a part of a function is a piece, those of the functions of a device add
        // up; where the coil and the contacts of a contactor name the same part, it is one contactor.
        type Functions<'s> = Vec<(&'s str, Vec<&'s Value>)>;
        let mut order: Vec<(&str, &str)> = Vec::new();
        let mut found: HashMap<(&str, &str), Functions> = HashMap::new();
        let mut totals = HashSet::new();
        for q in src.pages.iter().flat_map(|sheet| &sheet.placements).filter(|q| !src.parts_by_function || q.shows.is_empty()) {
            let terminal = src.definitions.get(&q.definition).is_some_and(|d| d.function == Function::Terminal);
            for (i, (number, count)) in q.parts.iter().enumerate() {
                if q.tag.is_empty() {
                    self.count("part without a device");
                    continue;
                }
                let key = (q.tag.as_str(), number.as_str());
                let of = found.entry(key).or_insert_with(|| {
                    order.push(key);
                    Vec::new()
                });
                if !src.parts_by_function {
                    if of.is_empty() {
                        of.push(("", vec![count]));
                    }
                    continue;
                }
                let function = if q.function.is_empty() { &q.id } else { &q.function };
                match of.iter_mut().find(|(f, _)| f == function) {
                    Some((_, counts)) => counts.push(count),
                    None => of.push((function, vec![count])),
                }
                // Of the parts of a terminal the first is the terminal, the others go with it.
                if terminal && i == 0 {
                    totals.insert(key);
                }
            }
        }
        for key in order {
            let data = out.entry(key.0.to_owned()).or_default();
            if data.parts.iter().any(|r| r.number == key.1) {
                continue;
            }
            let pieces: Vec<u32> = found[&key].iter().filter_map(|(_, counts)| self.pieces(key.0, key.1, counts)).collect();
            if !pieces.is_empty() {
                data.parts.push(part(key.1, pieces.iter().sum(), totals.contains(&key)));
            }
        }
        out
    }

    /// The largest of the quantities a function names; one where it names none. `None`: none can be read, the part is
    /// not put at the device.
    fn pieces(&mut self, tag: &str, number: &str, counts: &[&Value]) -> Option<u32> {
        let read: Vec<Quantity> = counts.iter().map(|v| quantity(v)).collect();
        if let Some(n) = read.iter().filter_map(|q| if let Quantity::Of(n) = q { Some(*n) } else { None }).max() {
            return Some(n);
        }
        if read.iter().any(|q| matches!(q, Quantity::Missing)) {
            self.count("part without a quantity");
            return Some(1);
        }
        self.count("part with an unreadable quantity");
        self.keep("parts_without_quantity", &format!("{tag} {number}"), json!(counts));
        None
    }

    fn strips(&mut self) -> BTreeMap<String, StripData> {
        let src = self.src;
        let mut terminals: HashMap<(&str, &str), Vec<&str>> = HashMap::new();
        for q in src.pages.iter().flat_map(|sheet| &sheet.placements) {
            let terminal = src.definitions.get(&q.definition).is_some_and(|d| d.function == Function::Terminal);
            if terminal && q.shows.is_empty() && !q.tag.is_empty() && !q.label.is_empty() {
                terminals.entry((&q.tag, &q.label)).or_default().push(&q.id);
            }
        }
        let mut wired = HashSet::new();
        for node in src.connections.iter().flat_map(|c| [&c.a, &c.b]).chain(src.same_net.iter().flatten()) {
            wired.insert(self.nets.root(node.clone()));
        }
        let mut out = BTreeMap::new();
        for (tag, s) in &src.strips {
            let mut data = StripData { order: s.terminals.clone(), pe_rail: s.pe_rail, spares: s.spares, levels: s.levels.clone(), ..Default::default() };
            for (i, group) in s.jumpers.iter().enumerate() {
                let members = s.jumper_members.iter().find(|(names, _)| same(names, group)).map(|(_, ids)| ids);
                let doubled = group.iter().any(|n| terminals.get(&(tag.as_str(), n.as_str())).is_some_and(|ids| ids.len() > 1));
                if let (Some(ids), true) = (members, doubled) {
                    if ids.iter().all(|id| self.name_is_one_net(id, &terminals, &wired)) && self.link(&mut data, ids) {
                        continue;
                    }
                }
                if !self.may_join(tag, s, group, &terminals, &wired) {
                    self.count("jumper left out");
                    continue;
                }
                let number = i as u32 + 1;
                data.jumpers.extend(group.iter().map(|n| (n.clone(), number)));
                if let Some(kind) = s.jumper_kinds.get(&i).and_then(|k| named(k)) {
                    data.jumper_kinds.insert(number, kind);
                }
            }
            for ids in &s.jumper_symbols {
                if ids.iter().all(|id| self.name_is_one_net(id, &terminals, &wired)) {
                    self.link(&mut data, ids);
                } else {
                    self.count("jumper left out");
                }
            }
            if data != StripData::default() {
                out.insert(tag.clone(), data);
            }
        }
        out
    }

    /// Joins terminals one after the other, each by its symbol; false where one has none.
    fn link(&self, data: &mut StripData, placements: &[String]) -> bool {
        let mut places: Vec<(usize, usize)> = placements.iter().filter_map(|id| self.symbol_of.get(id.as_str()).copied()).collect();
        if places.len() < placements.len() {
            return false;
        }
        places.sort_unstable();
        places.dedup();
        let ids: Vec<u64> = places.iter().map(|&(page, i)| self.pages[page].symbols[i].id).collect();
        for pair in ids.windows(2) {
            let known = data.links.iter().any(|l| (l.a.symbol, l.b.symbol) == (pair[0], pair[1]));
            if !known {
                let mut link = openecraft_core::model::JumperLink::default();
                (link.a.symbol, link.b.symbol) = (pair[0], pair[1]);
                data.links.push(link);
            }
        }
        ids.len() > 1
    }

    /// The net list knows the terminals of a jumper by their names: whether all with that of this one are in its net.
    fn name_is_one_net(&mut self, id: &str, terminals: &HashMap<(&str, &str), Vec<&str>>, wired: &HashSet<usize>) -> bool {
        let Some(all) = terminals.values().find(|all| all.contains(&id)) else { return true };
        let mut nets = HashSet::new();
        for id in all {
            nets.extend(self.wired_nets(id, wired));
        }
        all.len() == 1 || nets.len() <= 1
    }

    /// The nets of a placement that connections of the source end at.
    fn wired_nets(&mut self, id: &str, wired: &HashSet<usize>) -> HashSet<usize> {
        let pins = self.definition(id).map_or(0, |d| d.pins.len());
        (0..pins).map(|i| self.nets.root((id.to_string(), i))).filter(|net| wired.contains(net)).collect()
    }

    /// A jumper joins the terminals of its names as a whole: only where that joins no nets the source keeps apart.
    fn may_join(&mut self, tag: &str, s: &Strip, group: &[String], terminals: &HashMap<(&str, &str), Vec<&str>>, wired: &HashSet<usize>) -> bool {
        if group.iter().any(|n| s.ambiguous_names.contains(n)) {
            return false;
        }
        let mut nets = HashSet::new();
        let mut apart = false;
        for name in group {
            let ids = terminals.get(&(tag, name.as_str())).map_or(&[][..], |ids| ids);
            apart |= ids.len() > 1;
            for id in ids {
                let own = self.wired_nets(id, wired);
                apart |= own.len() > 1;
                nets.extend(own);
            }
        }
        nets.len() <= 1 || !apart
    }

    fn cable(&mut self, tag: &str, c: &Line) -> Cable {
        Cable {
            id: self.id(),
            tag: tag.into(),
            cable_type: c.kind.clone(),
            cores: c.cores.iter().map(|k| k.name.as_str()).collect::<Vec<_>>().join(" "),
            cross_section: c.cross_section.clone(),
            length: c.length as f32,
            part: c.part.clone(),
            description: c.description.clone(),
            values: values(&c.source, &c.values),
            ..Default::default()
        }
    }

    /// The cores of a cable whose colour or cross-section is not that of their name and of the cable, and its shield.
    fn build(&mut self, c: &Line) -> Value {
        let mut out = Map::new();
        let mut rows = Vec::new();
        for k in &c.cores {
            let color = k.color.split_whitespace().collect::<Vec<_>>().join("_");
            let own_color = !color.is_empty() && Some(color.as_str()) != k.name.split('#').next();
            let own_section = !k.cross_section.trim().is_empty() && k.cross_section.trim() != c.cross_section.trim();
            if own_color || own_section {
                let id = self.id();
                rows.push(json!({ "id": id, "name": k.name, "color": if own_color { k.color.as_str() } else { "" }, "cross_section": if own_section { k.cross_section.trim() } else { "" } }));
            }
        }
        if !rows.is_empty() {
            out.insert("core_rows".into(), rows.into());
        }
        if let Some(shielded) = c.shielded {
            let ends = match c.shield_ends.as_deref() {
                Some("first") => "First",
                Some("second") => "Second",
                Some("none") => "None",
                _ => "Both",
            };
            let id = self.id();
            out.insert("shields".into(), json!([{ "id": id, "extent": if shielded { "all" } else { "none" }, "ends": ends }]));
        }
        out.into()
    }

    fn structures(&mut self, prj: &mut Project) -> Result<(), String> {
        let src = self.src;
        let mut rows: Vec<Value> = Vec::new();
        let mut known: HashMap<(u8, Vec<&str>), u64> = HashMap::new();
        for s in &src.structures {
            let aspect = match s.aspect.as_str() {
                "Assignment" => 1,
                "Function" => 2,
                "Installation" => 3,
                "Location" => 4,
                "Other" => 5,
                "Product" => 6,
                _ => continue,
            };
            let levels: Vec<&str> = s.identifier.trim().split(if aspect == 6 { '-' } else { '.' }).filter(|l| !l.is_empty()).collect();
            let mut above = 0;
            for (i, level) in levels.iter().enumerate() {
                let next = known.len() as u64 + 1;
                let id = *known.entry((aspect, levels[..=i].to_vec())).or_insert(next);
                if id == next {
                    let mut row = json!({ "id": id, "aspect": aspect, "text": level });
                    if above != 0 {
                        row["parent"] = above.into();
                        if aspect == 6 {
                            row["join"] = "-".into();
                        }
                    }
                    rows.push(row);
                }
                above = id;
            }
            if above != 0 {
                let row = &mut rows[above as usize - 1];
                if s.defined {
                    row["defined"] = true.into();
                }
                if !s.description.is_empty() {
                    row["description"] = s.description.as_str().into();
                }
            }
        }
        // The rows refer to each other: numbers of their own until here.
        let base = self.next_id - 1;
        self.next_id += rows.len() as u64;
        for row in &mut rows {
            for key in ["id", "parent"] {
                if let Some(id) = row.get(key).and_then(Value::as_u64) {
                    row[key] = (id + base).into();
                }
            }
        }
        let mut names: HashMap<&str, (&str, &str, &str)> = HashMap::new();
        let doubled = src.pages.iter().any(|q| {
            let structure = (q.function.as_str(), q.location.as_str(), q.document.as_str());
            *names.entry(&q.name).or_insert(structure) != structure
        });
        let mut out = json!({ "segments": rows });
        if doubled {
            out["page_numbers"] = "per_designation".into();
        }
        prj.structures = record("structures", out)?;
        Ok(())
    }

    fn enclosure(&mut self, g: &Cabinet) -> Value {
        let mut e = json!({ "id": self.id(), "name": g.name, "part": g.part, "width": round(g.width), "height": round(g.height), "depth": 0.0, "device_tag": g.tag });
        // With a depth the ways of all wires are searched in the room of the enclosure, without a limit: that did not
        // end within minutes for a real cabinet. Left out it would be 250 mm. The user can enter it.
        let depths: Vec<_> = g.parts.iter().filter(|t| t.depth != 0.0).map(|t| json!({ "tag": t.tag, "part": t.part, "at": [round(t.at.0), round(t.at.1)], "depth": round(t.depth) })).collect();
        if g.depth != 0.0 || !depths.is_empty() {
            self.count("depth of an enclosure");
            self.keep("depth", &g.name, json!({ "enclosure": round(g.depth), "parts": depths }));
        }
        if let Some(plinth) = g.source.get("plinth").and_then(Value::as_f64).filter(|&h| h > 0.0) {
            e["build"] = json!({ "plinth": round(plinth) });
        }
        if matches!(g.kind.as_str(), "Assembly" | "Room") {
            e["kind"] = g.kind.as_str().into();
        }
        if let Some(q) = g.plate_origin {
            e["mounting_origin"] = json!(q.map(round));
        }
        if let Some((w, h)) = g.plate_size {
            e["mounting_size"] = json!([round(w), round(h)]);
        }
        if !g.source.is_empty() {
            self.keep("panel", &g.name, json!(g.source));
        }
        let mut items = Vec::new();
        for t in &g.parts {
            let mut i = json!({ "id": self.id(), "kind": t.kind, "x": round(t.at.0), "y": round(t.at.1), "w": round(t.width), "h": round(t.height), "tag": t.tag, "terminal": t.terminal, "part": t.part, "round": t.round });
            if t.z != 0.0 {
                i["z"] = json!(round(t.z));
            }
            if matches!(t.rotation % 360, 90 | 180 | 270) {
                i["rotation"] = (t.rotation % 360).into();
            }
            if !t.face.is_empty() && t.face != "Plate" {
                i["face"] = t.face.as_str().into();
            }
            if !t.source.is_empty() {
                self.keep("panel", &format!("{}:{}", g.name, i["id"]), json!(t.source));
            }
            items.push(i);
        }
        if g.width == 0.0 {
            let reach = |at: &str, size: &str| items.iter().map(|i| i[at].as_f64().unwrap_or(0.0) + i[size].as_f64().unwrap_or(0.0)).fold(0.0, f64::max);
            if !items.is_empty() {
                (e["width"], e["height"]) = (json!(round(reach("x", "w"))), json!(round(reach("y", "h"))));
            }
        }
        let mut paths = Vec::new();
        for w in g.paths.iter().filter(|w| w.points.len() > 1) {
            paths.push(json!({ "id": self.id(), "name": w.name, "kind": if matches!(w.kind.as_str(), "Wires" | "Cables" | "Tubes") { &w.kind } else { "Any" }, "points": w.points.iter().map(|q| q.map(round)).collect::<Vec<_>>(), "width": round(w.width.max(0.1)), "reserve": round(w.reserve) }));
        }
        e["items"] = items.into();
        e["paths"] = paths.into();
        e
    }
}

/// The same terminals.
fn same(a: &[String], b: &[String]) -> bool {
    let sorted = |names: &[String]| names.iter().map(|n| natural(n)).collect::<BTreeSet<_>>();
    sorted(a) == sorted(b)
}

fn interruption() -> Definition {
    Definition {
        key: INTERRUPTION.into(),
        name: "Interruption (import)".into(),
        function: Function::Interruption,
        graphics: vec![
            Graphic::Path { points: vec![(0.0, 0.0), (1.5, 0.0)], closed: false, filled: false, dashed: false, width: 0.25, color: None },
            Graphic::Field { kind: FieldKind::Label, at: (2.0, 0.0), size: 2.0, angle: 0.0, anchor: None },
        ],
        pins: vec![Pin { name: "1".into(), ..Default::default() }],
        ..Default::default()
    }
}
