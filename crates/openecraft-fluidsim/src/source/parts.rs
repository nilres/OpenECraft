//! The parts: symbols, tags, terminals and what the file says of them.

use super::*;
use crate::drawing::{draw, potential_value, shown_potential};
use crate::ratings::number;

/// Letters after IEC 81346-2 for parts without a tag, by a part of their reference; the first that fits.
const LETTERS: [(&str, &str); 23] = [
    ("ET.Source.", "GF"), ("ET.Sensor.", "BG"), ("DirectionalValve", "QM"), ("Valve.Directional", "QM"), ("Actuator", "MM"), ("Supply.AirSupply", "GQ"),
    ("Pump", "GP"), ("Supply.ServiceUnit", "HQ"), ("Supply.AirServiceUnit", "HQ"), ("Supply.Filter", "HQ"), ("Sensor.Manometer", "PG"), ("Sensor.", "BP"),
    ("FlowValve", "RZ"), ("CheckValve", "RM"), ("PressureValve", "BP"), ("Switch.", "SF"), ("Relay.Relay", "KF"), ("Relay.ValveSolenoid", "MB"), ("Lamp", "PF"),
    ("Supply.Silencer", "RN"), ("Supply.BlindPlug", "XM"), ("ET.", "EA"), ("Digital.", "KF"),
];

/// Height of a device tag in the project.
const TAG: f64 = 2.5;
/// Strip for terminals without one.
const STRIP: &str = "-X";

impl<'a> Reader<'a, '_> {
    pub(super) fn read_parts(&mut self) {
        let mut index: HashMap<&str, usize> = HashMap::new();
        let objects: Vec<Object> = self.circuit.objects.iter().copied().filter(|o| matches!(o.e.name.as_str(), "component" | "terminal") && o.e.attr("symbol-ref").is_some()).collect();
        let mut shafts = 0;
        for o in objects {
            let Some(symbol) = self.circuit.symbol(o) else {
                self.report.find(LossKind::Missing, "object whose symbol the file does not have", o.id().into());
                continue;
            };
            let all = symbol.connectors();
            shafts += all.iter().filter(|c| c.kind() == "rotational").count();
            if o.reference().starts_with("Grafcet.") {
                continue;
            }
            if o.e.name == "component" && o.reference().is_empty() {
                self.report.count(LossKind::Missing, "graphics of the sheet without a class (frame, title block, cells of tables)", 1);
                continue;
            }
            let (turn, middle, sheet) = (Turn::new(o), center(o.e), self.sheets.of(o));
            let own: HashMap<Key, &str> = o.e.children("connector").filter_map(|c| c.attr("ident")).map(|n| (o.key(n), n)).collect();
            let pins: Vec<At> = all.iter().filter(|c| matches!(c.kind(), "pneumatic" | "hydraulic" | "electric" | "digital") && c.e.attr("visible") != Some("false")).map(|c| {
                let key = (symbol.layers[c.layer].name, c.id());
                let name = [c.designation(), own.get(&key).copied().unwrap_or("")].into_iter().find(|n| !n.is_empty()).unwrap_or(c.id());
                let q = turn.point(c.at);
                At { key, name, kind: c.kind(), at: round(sheet.at((middle.0 + q.0, middle.1 + q.1))) }
            }).collect();
            if pins.is_empty() {
                self.report.find(LossKind::Missing, "object without a fluid or electrical connection point", if o.reference().is_empty() { &o.e.name } else { o.reference() }.into());
                continue;
            }
            let tag = if o.e.name == "component" { value_at(o.e, "dki-data/designation") } else { "" };
            if !o.reference().ends_with(".MultiPin") {
                self.of_parts.extend(refs(o.e).into_iter().chain(symbol.layers.iter().flat_map(|l| refs(l.e))));
            }
            let part = Part { o, class: value_at(o.e, "classification-data/type"), tag: if tag.starts_with('?') { "" } else { tag }.into(), added: false, potential: String::new(), pins, page: sheet.page, symbol };
            match index.get(o.id()) {
                Some(&i) => self.parts[i] = part,
                None => {
                    index.insert(o.id(), self.parts.len());
                    self.parts.push(part);
                }
            }
        }
        self.report.count(LossKind::Missing, "shafts between machines: the project has no mechanical connection points", shafts);
    }

    /// Potentials of one value are one net in FluidSIM and get one name: the one shown, if it is the only one and that of
    /// no other value.
    pub(super) fn name_potentials(&mut self) {
        let mut groups: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for (i, p) in self.parts.iter().enumerate().filter(|p| p.1.is_potential()) {
            groups.entry(potential_value(p.o)).or_default().push(i);
        }
        let shown: BTreeMap<&String, BTreeSet<&str>> = groups.iter().map(|(v, of)| (v, of.iter().filter_map(|&i| shown_potential(self.parts[i].o)).collect())).collect();
        let mut names = Vec::new();
        for (value, of) in &groups {
            let own = &shown[value];
            let only = own.iter().next().copied().filter(|n| own.len() == 1 && shown.values().filter(|s| s.contains(n)).count() == 1 && (*n == value || !groups.contains_key(*n)));
            if own.len() > 1 || own.len() == 1 && only.is_none() && !own.contains(value.as_str()) {
                let place = format!("{value}: {}", own.iter().copied().collect::<Vec<_>>().join(", "));
                self.report.find(LossKind::Ambiguous, "potentials of one value with different names, or one name for different values: named by the value", place);
            }
            let name = only.unwrap_or(value);
            names.extend(of.iter().map(|&i| (i, name.to_string())));
        }
        for (i, name) in names {
            self.parts[i].potential = name;
        }
    }

    pub(super) fn name_devices(&mut self) {
        self.shared.tags.extend(self.parts.iter().map(|p| p.tag.clone()).filter(|t| !t.is_empty()));
        let mut order: Vec<usize> = (0..self.parts.len()).collect();
        order.sort_by(|&a, &b| {
            let at = |i: usize| file::corner(self.parts[i].o.e);
            at(a).0.total_cmp(&at(b).0).then(at(a).1.total_cmp(&at(b).1))
        });
        let mut last: HashMap<&str, usize> = HashMap::new();
        for &i in &order {
            let p = &mut self.parts[i];
            if !p.tag.is_empty() || !p.is_device() {
                continue;
            }
            let letter = LETTERS.iter().find(|l| p.o.reference().contains(l.0)).map_or(if p.o.reference().starts_with(['P', 'H']) { "QM" } else { "A" }, |l| l.1);
            let n = last.entry(letter).or_default();
            p.tag = loop {
                *n += 1;
                let tag = format!("-{letter}{n}");
                if self.shared.tags.insert(tag.clone()) {
                    break tag;
                }
            };
            p.added = true;
            self.report.find(LossKind::Note, "device tag added: the file has none", p.tag.clone());
        }
        // Terminals: the tag is the strip, `potential` the number.
        let terminals: Vec<usize> = order.into_iter().filter(|&i| self.parts[i].is_terminal()).collect();
        let written = |p: &Part| (value_at(p.o.e, "terminal-data/terminal-strip").to_string(), value_at(p.o.e, "terminal-data/description").to_string());
        for &i in &terminals {
            let (strip, number) = written(&self.parts[i]);
            if !number.is_empty() {
                self.shared.terminals.entry(if strip.is_empty() { STRIP.into() } else { strip }).or_default().insert(number);
            }
        }
        for i in terminals {
            let (mut strip, mut number) = written(&self.parts[i]);
            if strip.is_empty() {
                strip = STRIP.into();
                self.report.count(LossKind::Note, "terminal strip -X added: the file has none", 1);
            }
            if number.is_empty() {
                let used = self.shared.terminals.entry(strip.clone()).or_default();
                number = (1..).map(|n: usize| n.to_string()).find(|n| !used.contains(n)).unwrap_or_default();
                used.insert(number.clone());
                self.report.find(LossKind::Note, "terminal number added: the file has none", format!("{strip}:{number}"));
            }
            (self.parts[i].tag, self.parts[i].potential) = (strip, number);
        }
    }

    pub(super) fn place_parts(&mut self) {
        let parts = std::mem::take(&mut self.parts);
        let coils: HashSet<&str> = parts.iter().filter(|p| p.is_coil()).map(|p| p.tag.as_str()).collect();
        let shared: HashSet<String> = std::mem::take(&mut self.shared.coils);
        let coils: HashSet<&str> = coils.into_iter().chain(shared.iter().map(String::as_str)).filter(|t| !t.is_empty()).collect();
        let (mut drawn_only, mut unread, mut kept, mut unknown) = (0, 0, 0, Vec::new());
        for p in &parts {
            let function = main_function(p, &coils);
            let found = positions(&p.symbol);
            unread += usize::from(found.is_err());
            let ways = found.ok().flatten().unwrap_or_default();
            drawn_only += usize::from(!ways.is_empty());
            let sheet = self.sheets.of(p.o);
            let at = round(sheet.at(center(p.o.e)));
            let turn = Turn::new(p.o);
            let graphics = if function == Function::Junction {
                vec![Graphic::Circle { center: (0.0, 0.0), radius: 0.5, filled: true, color: None }]
            } else {
                self.graphics(draw(p.o, p.class, &p.symbol, &ways), &turn, sheet.scale)
            };
            // A pressure switch and the like: the fluid part and one with the electrical points.
            let split = function == Function::Main && p.pins.iter().any(At::is_fluid) && !p.pins.iter().all(At::is_fluid);
            let of = |i: usize| usize::from(split && !p.pins[i].is_fluid());
            let labels = self.labels(p, function, split, at);
            let mut definition_data = json!({ "object_ref": p.o.reference(), "class": p.class });
            if !ways.is_empty() {
                definition_data["positions"] = ways.iter().map(|w| json!({ "ways": w.ways, "blocked": w.blocked })).collect();
                if let Some(n) = rest(p.o, ways.len()) {
                    definition_data["rest"] = n.into();
                }
            }
            let mut graphics = Some(graphics);
            let description = value_at(p.o.e, "dki-data/description");
            for (half, texts) in labels.into_iter().enumerate().take(1 + usize::from(split)) {
                let pins: Vec<Pin> = (0..p.pins.len()).filter(|&i| of(i) == half).map(|i| &p.pins[i]).map(|q| Pin { name: q.name.into(), at: round((q.at.0 - at.0, q.at.1 - at.1)), port: None }).collect();
                let mut graphics = graphics.take().unwrap_or_else(|| pins.iter().map(|q| Graphic::Circle { center: q.at, radius: 0.6, filled: false, color: None }).collect());
                graphics.extend(texts);
                let joined = matches!(function, Function::Terminal | Function::Junction);
                let fluid = p.pins.iter().any(|q| q.is_fluid()) && (half == 0 || !split) && (split || p.pins.iter().all(At::is_fluid));
                let name = [description, p.o.reference().rsplit('.').next().unwrap_or("")].into_iter().find(|n| !n.is_empty()).unwrap_or(&p.o.e.name);
                let definition = self.definition(Definition {
                    name: name.into(),
                    domain: if fluid { Domain::Fluid } else { Domain::Electrical },
                    function: if half == 1 { Function::Connection } else { function },
                    graphics,
                    bridges: if joined { (1..pins.len()).map(|i| (0, i)).collect() } else { Vec::new() },
                    pins,
                    source: BTreeMap::from([("fluidsim".to_string(), if half == 0 { definition_data.clone() } else { json!({ "object_ref": p.o.reference() }) })]),
                    // FluidSIM shows no tag that was added here.
                    show_tag: p.added.then_some(false),
                    ..Default::default()
                });
                let mut placement = Placement { id: format!("{}#{half}", p.o.id()), definition, at, ..Default::default() };
                match function {
                    Function::Potential => {
                        placement.label = p.potential.clone();
                        self.potentials.push((p.page, at, p.potential.clone()));
                    }
                    Function::Terminal => {
                        (placement.tag, placement.label) = (p.tag.clone(), p.potential.clone());
                        let strip = self.out.strips.entry(p.tag.clone()).or_default();
                        if !strip.terminals.contains(&p.potential) {
                            strip.terminals.push(p.potential.clone());
                        }
                        let missing = |path: &str, what: &'static str| value_at(p.o.e, path).is_empty().then_some(what);
                        let added: Vec<&str> = [missing("terminal-data/terminal-strip", "tag"), missing("terminal-data/description", "terminal")].into_iter().flatten().collect();
                        if !added.is_empty() {
                            placement.source.insert("import.added".into(), added.join(",").into());
                        }
                    }
                    Function::Junction => {}
                    _ => {
                        placement.tag = p.tag.clone();
                        if p.added {
                            placement.source.insert("import.added".into(), "tag".into());
                        }
                        if half == 0 {
                            placement.function_text = shown_values(p.o).join(", ");
                            let box_of_tag = p.o.e.child("dki-data").and_then(|d| d.child("designation")).and_then(|d| d.attr("display-ref"));
                            if let Some((t, ..)) = self.shown(box_of_tag).filter(|_| !p.added) {
                                // The project places the left end of the tag by its upper edge.
                                let q = sheet.at((value(t.e, "x1"), center(t.e).1));
                                placement.text_places.insert("tag".into(), (r2(q.0 - at.0), r2(q.1 - at.1 - 0.675 * TAG), None, 0.0));
                            }
                        }
                    }
                }
                self.out.pages[p.page].placements.push(placement);
            }
            if split {
                self.report.find(LossKind::Note, "part with fluid and electrical points: its electrical ones are a symbol of their own with the same tag", p.tag.clone());
            }
            if p.is_device() {
                let ratings = Ratings::of(p.o);
                kept += p.o.values().filter(|v| v.name != "state").count() - ratings.used;
                unknown.extend(ratings.unknown);
                let device = self.out.devices.entry(p.tag.clone()).or_default();
                if device.description.is_empty() && matches!(function, Function::Main | Function::Coil) {
                    device.description = description.into();
                }
                device.values.extend(ratings.values.into_iter().map(|(k, v)| (k.to_string(), v.into())));
            }
            let values: BTreeMap<&str, &str> = p.o.values().filter_map(|v| Some((v.attr("ident")?, v.attr("value").unwrap_or("")))).collect();
            self.out.raw.insert(format!("fluidsim:{}", p.o.id()), json!({ "object_ref": p.o.reference(), "class": p.class, "tag": p.tag, "values": values, "description": description }));
        }
        self.report.count(LossKind::GraphicOnly, "positions of directional valves: drawn, and kept with the symbol", drawn_only);
        self.report.count(LossKind::Missing, "positions of a directional valve that cannot be read", unread);
        self.report.count(LossKind::Missing, "values for the simulation of FluidSIM without a property in the project, kept with it as data", kept);
        for name in unknown {
            self.report.find(LossKind::Missing, "rating in a unit not known, kept as data only", name);
        }
        let mut owners: BTreeMap<&str, usize> = BTreeMap::new();
        for p in parts.iter().filter(|p| p.is_device() && !p.is_coil() && !(p.contact().is_some() && coils.contains(p.tag.as_str()))) {
            *owners.entry(&p.tag).or_default() += 1;
        }
        for (tag, n) in owners.into_iter().filter(|o| o.1 > 1) {
            self.report.find(LossKind::Ambiguous, "one tag for several parts of their own, not renamed", format!("{tag} ×{n}"));
        }
        self.parts = parts;
    }

    /// The texts FluidSIM shows at the connection points of a part, and those of its values that are not in the function
    /// text: for the fluid part and for the electrical one.
    fn labels(&self, p: &Part<'a>, function: Function, split: bool, origin: Point) -> [Vec<Graphic>; 2] {
        let mut out = [Vec::new(), Vec::new()];
        if matches!(function, Function::Terminal | Function::Junction) {
            return out;
        }
        let mut seen: HashSet<&str> = HashSet::new();
        let mut show = |id: Option<&str>, half: &dyn Fn(&str) -> usize| {
            if let Some((t, text, at, size)) = self.shown(id).filter(|s| !seen.contains(s.0.id())) {
                seen.insert(t.id());
                out[half(text)].push(Graphic::Text { at: round((at.0 - origin.0, at.1 - origin.1)), text: text.into(), size, angle: 0.0, anchor: None, color: None });
            }
        };
        // A solenoid at a valve is a link to it.
        for c in p.symbol.layers.iter().flat_map(|l| l.e.descendants("connector")).filter(|c| c.attr("type") != Some("electric-label")) {
            let fluid = matches!(c.attr("type"), Some("pneumatic" | "hydraulic"));
            show(c.attr("display-ref"), &|text| usize::from(split && !fluid && p.pins.iter().any(|q| !q.is_fluid() && q.name == text)));
        }
        if function != Function::Potential {
            for a in p.o.attributes() {
                let name = a.attr("name").unwrap_or("");
                if name == "~DKIDescript" || name.starts_with("^#") && is_formula(a) {
                    show(a.attr("display-ref"), &|_| 0);
                }
            }
        }
        out
    }

    /// Which solenoids operate a valve and which switches a cylinder.
    pub(super) fn fluid_links(&mut self) {
        let mut links: BTreeMap<&str, Vec<String>> = BTreeMap::new();
        for p in self.parts.iter().filter(|p| p.is_device()) {
            for l in p.symbol.layers.iter().filter(|l| l.name.starts_with("AEML") || l.name.starts_with("AEMR")) {
                for name in l.e.descendants("connector").into_iter().filter(|c| c.attr("type") == Some("electric-label")).filter_map(|c| c.attr("designation")).filter(|d| !d.is_empty()) {
                    let of = links.entry(&p.tag).or_default();
                    if !of.iter().any(|n| n == name) {
                        of.push(name.into());
                    }
                }
            }
        }
        // The marks of a distance rule belong to the cylinder next to it.
        let cylinders: Vec<(&Part, Point)> = self.parts.iter().filter(|p| ["Pneu.Actuator.", "Hyd.Actuator."].iter().any(|a| p.o.reference().starts_with(a))).map(|p| (p, center(p.o.e))).collect();
        let switches: HashSet<&str> = self.parts.iter().filter(|p| p.is_device() && (p.contact().is_some() || p.class == "valve")).map(|p| p.tag.as_str()).collect();
        let mut marks: BTreeMap<&str, Vec<(&str, f64, f64, f64)>> = BTreeMap::new();
        for rule in self.circuit.objects.iter().filter(|o| o.reference() == "Mech.FS3.DistanceRule") {
            let at = center(rule.e);
            let gap = |p: Point| (p.0 - at.0).hypot(p.1 - at.1);
            let Some((cylinder, _)) = cylinders.iter().min_by(|a, b| gap(a.1).total_cmp(&gap(b.1))) else { break };
            for i in 1..7 {
                let name = rule.values().find(|v| v.attr("ident") == Some(&format!("label{i}"))).and_then(|v| v.attr("value")).unwrap_or("").trim();
                let (from, to) = (number(*rule, &format!("x{i}1")), number(*rule, &format!("x{i}2")));
                if let (false, Some((from, to))) = (name.is_empty(), from.zip(to).filter(|r| 0.0 <= r.0 && r.0 <= r.1)) {
                    let stroke = number(cylinder.o, "xMax").filter(|s| *s != 0.0).unwrap_or(to.max(1.0));
                    marks.entry(&cylinder.tag).or_default().push((name, from, to, stroke));
                }
            }
        }
        let mut lost = Vec::new();
        for (cylinder, all) in marks {
            self.report.count(LossKind::Different, "mark of a distance rule without a switch of its name", all.iter().filter(|m| !switches.contains(m.0)).count());
            let known: Vec<_> = all.iter().filter(|m| switches.contains(m.0)).collect();
            let out = known.iter().find(|m| m.2 >= 0.95 * m.3).map(|m| m.0);
            let back = known.iter().find(|m| m.1 <= 0.05 * m.3 && Some(m.0) != out).map(|m| m.0).filter(|_| out.is_some());
            if let Some(out) = out {
                links.insert(cylinder, [Some(out), back].into_iter().flatten().map(str::to_string).collect());
            }
            lost.extend(known.iter().filter(|m| Some(m.0) != out && Some(m.0) != back).map(|m| format!("{cylinder} {} {}–{} mm", m.0, m.1, m.2)));
        }
        if !links.is_empty() {
            self.out.fluid = json!({ "links": links });
        }
        for place in lost {
            self.report.find(LossKind::Missing, "mark of a distance rule that is neither the first at the end nor at the start of a stroke", place);
        }
    }

    pub(super) fn left_out(&mut self) {
        for (name, what) in [("table", "tables of the sheet: the project makes its lists itself"), ("state-diag", "state diagrams"), ("parts-list", "parts lists of the sheet: the project makes its lists itself")] {
            let count = self.circuit.named(name).count();
            self.report.count(LossKind::Missing, what, count);
        }
    }
}

/// The text boxes that show something of `e`.
fn refs(e: &openecraft_base::xml::Element) -> Vec<&str> {
    let own = e.attr("display-ref").filter(|r| !r.is_empty());
    own.into_iter().chain(e.children.iter().flat_map(refs)).collect()
}

/// Shown with the sign of a quantity, such as `p0 = 2 bar`.
fn is_formula(a: &openecraft_base::xml::Element) -> bool {
    a.attr("comment").is_some_and(|c| c.contains("FTPVar"))
}

/// The values of a part that make its function text.
fn shown_values<'a>(o: Object<'a>) -> Vec<&'a str> {
    let all = o.attributes().into_iter().filter(|a| a.attr("name").is_some_and(|n| n.starts_with("^#")) && a.attr("display-ref").is_some_and(|r| !r.is_empty()) && !is_formula(a));
    all.filter_map(|a| a.attr("value")).map(str::trim).filter(|v| !v.is_empty()).collect()
}
