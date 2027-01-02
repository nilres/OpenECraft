//! Connections, devices, parts, strips, cables and what else the project holds beside its pages.

use super::routes::cross_section;
use super::*;
use crate::project::{number_in, shown, PanelTerminal, Part, Strip};
use openecraft_import::model::{Cable, Connection, Core, Device, Loss, LossKind};

/// Fields of the project in the title blocks, by those of this program.
const FIELDS: [(&str, &[&str]); 9] = [
    ("project.description", &["Projektbeschreibung"]),
    ("project.company", &["ProjektHersteller"]),
    ("project.creator", &["ProjektBearbeiter"]),
    ("project.date", &["ProjektDatum"]),
    ("project.number", &["ProjektNummer", "ProjektZeichnungsnummer"]),
    ("project.customer", &["ProjektKunde"]),
    ("project.customer_number", &["ProjektKundennummer"]),
    ("project.checked_by", &["ProjektPruefer"]),
    ("project.standard", &["ProjektNorm"]),
];

/// Kind of a report page, the report of this program and the title printed on such pages.
const REPORTS: [(&str, &str, &str); 10] = [
    ("wstec", "terminal_diagram", "Klemmenplan"),
    ("wscbc", "cable_diagram", "Kabelplan"),
    ("wscbl", "cable_overview", "Kabelliste"),
    ("wscnl", "connection_list", "Verdrahtungsplan"),
    ("wssml", "table_of_contents", "Inhaltsverzeichnis"),
    ("wsmal", "bill_of_materials", "Materialliste"),
    ("wsplc", "plc_assignment", "E/A-Übersicht SPS"),
    ("wspgc", "plug_diagram", "Stecker- und Buchsenplan"),
    ("wsrfc", "device_connections", "Betriebsmittelplan"),
    ("wspil", "pct_loops", "Messstellenliste"),
];

impl Writer {
    pub(super) fn records(&mut self, name: &str) {
        self.info(name);
        self.connections();
        let strips = std::mem::take(&mut self.p.strips);
        for (tag, s) in &strips {
            let s = self.strip(tag, s);
            self.out.strips.insert(tag.clone(), s);
        }
        self.p.strips = strips;
        self.cables();
        for (tag, d) in &self.p.devices {
            if !d.description.is_empty() || !d.parts.is_empty() {
                let parts = d.parts.iter().map(|(n, c)| (n.clone(), (*c).into())).collect();
                self.out.devices.insert(tag.clone(), Device { description: d.description.clone(), parts, totals: d.totals.iter().cloned().collect(), ..Default::default() });
            }
        }
        // The size of a profile is that of its section: with it, the program would count its length in pieces.
        let profiles: HashSet<&str> = self.p.panel.iter().filter(|i| matches!(i.kind, crate::project::ItemKind::Rail | crate::project::ItemKind::Duct)).map(|i| i.part.as_str()).collect();
        self.out.parts = self.p.parts.values().map(|p| (p.number.clone(), part(p, profiles.contains(p.number.as_str())))).collect();
        self.out.potentials = self.p.potentials.iter().map(|(n, kind)| json!({ "name": n, "kind": kind, "voltage": "", "description": "" })).collect();
        self.out.languages = std::mem::take(&mut self.p.languages);
        self.presentations();
        self.plc();
    }

    /// The program draws each line as the potential whose name it carries; a potential here has one kind of line.
    fn presentations(&mut self) {
        let shown = &self.p.presentations;
        let patterned = self.p.connections.iter().filter_map(|c| shown.get_key_value(c.potential.trim())).filter(|p| p.1.pattern != "0");
        let (mut count, mut names) = (0, BTreeSet::new());
        for (name, _) in patterned {
            count += 1;
            names.insert(name.as_str());
        }
        if count > 0 {
            self.out.losses.push(Loss { kind: LossKind::Different, text: "line pattern of a potential".into(), count, place: names.into_iter().collect::<Vec<_>>().join("; ") });
        }
        if !shown.is_empty() {
            self.out.raw.insert("wscad:potentials".into(), json!(shown));
        }
    }

    fn info(&mut self, name: &str) {
        let info = &self.p.info;
        let title = info.get("ProjektName").map_or("", |n| n.split('\n').next().unwrap_or("").trim());
        self.out.name = [title, name].into_iter().find(|n| !n.is_empty()).unwrap_or("WSCAD").into();
        self.out.format = "wscad".into();
        self.out.drawn_targets_by_net = true;
        self.out.info = info.clone();
        for (field, names) in FIELDS {
            if let Some(v) = names.iter().filter_map(|n| info.get(*n)).map(|v| v.trim()).find(|v| !v.is_empty()) {
                self.out.info.insert(field.into(), v.replace('\n', " ").replace('\r', ""));
            }
        }
        // The revision of the project is that of all pages, where it is one.
        let last = |p: &Page| p.revisions.iter().filter(|r| !r.name.trim().is_empty()).max_by_key(|r| r.number).map_or(String::new(), |r| r.name.trim().to_owned());
        let revisions: BTreeSet<String> = self.p.pages.iter().map(last).collect();
        if let (1, Some(r)) = (revisions.len(), revisions.first().filter(|r| !r.is_empty())) {
            self.out.info.insert("project.revision".into(), r.clone());
        }
    }

    pub(super) fn connections(&mut self) {
        let core_ids: HashMap<(&str, &str), i64> = self.p.cables.values().flat_map(|c| c.cores.iter().map(|a| ((c.tag.as_str(), a.name.as_str()), a.id))).collect();
        let undrawn: HashMap<i64, &String> = self.undrawn.iter().map(|(id, name)| (*id, name)).collect();
        let (mut lost, mut parallel) = (Vec::new(), Vec::new());
        let has_data = |c: &crate::project::Connection| [&c.color, &c.cross_section, &c.kind, &c.number, &c.cable, &c.core, &c.potential].iter().any(|v| !v.is_empty());
        for c in &self.p.connections {
            if self.p.functions.get(c.a.0).is_none() && self.p.functions.get(c.b.0).is_none() {
                if has_data(c) {
                    lost.push(c.id.to_string());
                }
                continue;
            }
            if self.joined.contains(&c.id) && has_data(c) {
                parallel.push(c.id.to_string());
            }
            let node = |n: Node| (format!("F{}", n.0), n.1);
            let placed = self.points.contains_key(&c.a) && self.points.contains_key(&c.b);
            let mut source = Values::new();
            if c.jumper || c.jumper_at_arrow {
                source.insert("kind".into(), "jumper".into());
            }
            source.extend(super::not_printed());
            if let Some(by) = self.shared.get(&c.id) {
                source.insert("drawn_by".into(), format!("C{by}").into());
            }
            if let Some(name) = undrawn.get(&c.id) {
                self.out.net_names.retain(|n| n.0 != node(c.a));
                self.out.net_names.push((node(c.a), (*name).clone()));
            }
            self.out.connections.push(Connection {
                id: format!("C{}", c.id),
                a: node(c.a),
                b: node(c.b),
                color: c.color.clone(),
                cross_section: cross_section(&c.cross_section),
                cable: c.cable.clone(),
                core: c.core.clone(),
                core_id: core_ids.get(&(c.cable.as_str(), c.core.as_str())).map(i64::to_string).unwrap_or_default(),
                potential: c.potential.clone(),
                wire_type: c.kind.clone(),
                number: c.number.clone(),
                draw: true,
                drawn: placed && !undrawn.contains_key(&c.id),
                source,
                ..Default::default()
            });
        }
        if !lost.is_empty() {
            self.p.findings.insert("data of a connection between no devices", lost);
        }
        if !parallel.is_empty() {
            self.p.findings.insert("data of a connection between points others join already", parallel);
        }
        let mut nets: Vec<Vec<model::Node>> = Vec::new();
        let mut at: HashMap<usize, usize> = HashMap::new();
        for &node in self.points.keys() {
            let i = *at.entry(self.p.nets.root(node)).or_insert(nets.len());
            if i == nets.len() {
                nets.push(Vec::new());
            }
            nets[i].push((format!("F{}", node.0), node.1));
        }
        self.out.same_net = nets.into_iter().filter(|n| n.len() > 1).collect();
    }

    fn strip(&mut self, tag: &str, s: &Strip) -> model::Strip {
        let mut order: Vec<String> = Vec::new();
        for (n, _) in s.terminals.iter().filter(|t| !t.0.is_empty()) {
            if !order.contains(n) {
                order.push(n.clone());
            }
        }
        let panel: Vec<PanelTerminal> = self.p.panel_terminals.iter().filter(|t| t.tag == tag).cloned().collect();
        let added = add_from_panel(&mut order, &panel);
        let mut levels: BTreeMap<String, u8> = BTreeMap::new();
        for (n, id) in s.terminals.iter().filter(|t| !s.repeated.contains(&t.0)) {
            if let Some(l) = s.levels.get(id).and_then(|&l| l.try_into().ok()) {
                levels.insert(n.clone(), l);
            }
        }
        // A terminal of the panel only: its level by the same rule as in the diagrams.
        let place = |n: &str| panel.iter().find(|t| t.number == n).map(|t| ((t.page, t.at.1.round_ties_even() as i64, (t.at.0 * 10.0).round_ties_even() as i64), t.level));
        let mut open: Vec<String> = s.open_levels.iter().map(|(n, l, why)| format!("{tag}:{n}, level {l}: {why}")).collect();
        for n in &added {
            let Some((here, level)) = place(n).filter(|p| p.1 > 1) else { continue };
            let before = order.iter().position(|o| o == n).and_then(|i| i.checked_sub(1)).map(|i| &order[i]);
            let below = before.map(|b| levels.get(b).map_or_else(|| place(b).map_or(1, |p| p.1.max(1)), |&l| l.into()));
            if below == Some(level - 1) && before.and_then(|b| place(b)).is_some_and(|p| p.0 == here) {
                levels.extend(u8::try_from(level).ok().map(|l| (n.clone(), l)));
            } else {
                open.push(format!("{tag}:{n}, level {level}"));
            }
        }
        if !open.is_empty() {
            self.p.findings.entry("level of a terminal").or_default().extend(open);
        }
        let ids = |ids: &[i64]| ids.iter().map(|id| format!("F{id}")).collect::<Vec<_>>();
        model::Strip {
            terminals: order,
            jumpers: s.jumpers.clone(),
            levels,
            jumper_members: s.jumper_members.iter().map(|(n, m)| (n.clone(), ids(m))).collect(),
            jumper_symbols: s.jumper_symbols.iter().map(|m| ids(m)).collect(),
            ..Default::default()
        }
    }

    fn cables(&mut self) {
        for (tag, c) in &self.p.cables {
            let mut values = Values::new();
            for a in &c.cores {
                for (k, v) in [("color", &a.color), ("text", &a.text)] {
                    if !v.is_empty() {
                        values.insert(format!("core.{}.{k}", a.name), v.clone().into());
                    }
                }
            }
            if !c.color_code.is_empty() {
                values.insert("wscad.color_code".into(), c.color_code.clone().into());
            }
            if let Some((from, to)) = &c.ends {
                values.insert("cable.source".into(), from.clone().into());
                values.insert("cable.target".into(), to.clone().into());
            }
            if !c.shield_note.is_empty() {
                self.p.findings.entry("end of a cable shield").or_default().push(format!("{tag}: {}", c.shield_note));
            }
            self.out.cables.insert(tag.clone(), Cable {
                kind: c.kind.clone(),
                length: number_in(&c.length),
                part: c.part.clone(),
                description: c.kind.clone(),
                cores: c.cores.iter().map(|a| Core { id: a.id.to_string(), name: a.name.clone(), color: a.color.clone(), ..Default::default() }).collect(),
                values,
                shielded: c.shielded.then_some(true),
                shield_ends: c.shield_ends.map(Into::into),
                ..Default::default()
            });
        }
    }

    pub(super) fn plc(&mut self) {
        let mut cards: Vec<&Function> = self.p.functions.iter().filter(|f| f.duty == Duty::PlcCard && !f.tag.is_empty()).collect();
        cards.sort_by_key(|f| f.id);
        for f in cards {
            if self.out.plc_cards.contains_key(&f.tag) {
                continue;
            }
            let mut card = serde_json::Map::new();
            // `E1.0` starts at byte 1.
            let address = f.plc_address.rsplit_once('.').filter(|(a, b)| a.ends_with(|c: char| c.is_ascii_digit()) && b.bytes().all(|c| c.is_ascii_digit())).map_or(f.plc_address.as_str(), |a| a.0);
            let digits = address.trim_start_matches(|c: char| !c.is_ascii_digit());
            if let Ok(byte) = digits.rsplit(|c: char| !c.is_ascii_digit()).next().unwrap_or("").parse::<u32>() {
                card.insert("start_byte".into(), byte.into());
            }
            let text = if f.plc_text.is_empty() { &f.designation } else { &f.plc_text };
            if !text.is_empty() {
                card.insert("description".into(), text.clone().into());
            }
            self.out.plc_cards.insert(f.tag.clone(), card.into());
            if f.plc_cpu {
                self.out.stations.push(json!({ "name": f.tag, "kind": "Controller", "tag": f.tag }));
            }
        }
    }

    /// One page for each kind of report the source has; the program fills and divides it itself.
    pub(super) fn report_pages(&mut self) {
        let mut kinds: Vec<(&str, BTreeSet<&str>)> = Vec::new();
        for (file_type, name) in &self.p.reports {
            let Some((_, report, title)) = REPORTS.iter().find(|r| r.0 == file_type) else {
                self.p.findings.entry("page of an unknown kind").or_default().push(name.clone());
                continue;
            };
            match kinds.iter_mut().find(|k| k.0 == *report) {
                Some(k) => _ = k.1.insert(title),
                None => kinds.push((report, [*title].into())),
            }
        }
        for (i, (kind, titles)) in kinds.into_iter().enumerate() {
            let mut name = format!("A{}", i + 1);
            while self.out.pages.iter().any(|p| p.name == name) {
                name.push('\'');
            }
            self.out.pages.push(model::Page { name, title: titles.into_iter().collect::<Vec<_>>().join(", "), kind: json!({ "Report": kind }), ..Default::default() });
        }
    }

    pub(super) fn losses(&mut self) {
        for (what, places) in std::mem::take(&mut self.p.findings) {
            let kind = match what {
                "order of a strip from the database" => LossKind::Note,
                "level of a terminal" | "end of a cable shield" | "arrow without a partner" | "point at several symbols whose potentials differ or are not said" | "part number of two manufacturers" => LossKind::Ambiguous,
                "symbol of a page without its project" | "line of a page without its project" => LossKind::GraphicOnly,
                "several cables of one tag" => LossKind::Different,
                _ => LossKind::Missing,
            };
            self.out.losses.push(Loss { kind, text: what.into(), count: places.len(), place: places.join("; ") });
        }
        let mut left_out: BTreeMap<&str, usize> = BTreeMap::new();
        for (what, n) in self.p.pages.iter().flat_map(|p| &p.left_out) {
            *left_out.entry(what).or_default() += n;
        }
        self.out.losses.extend(left_out.into_iter().map(|(what, count)| Loss { kind: LossKind::Missing, text: format!("graphic: {what}"), count, ..Default::default() }));
        for (name, _) in self.p.pages.iter().flat_map(|p| &p.images).filter(|i| !i.1) {
            self.out.losses.push(Loss { kind: LossKind::Missing, text: "linked image".into(), count: 1, place: name.clone() });
        }
    }
}

/// Puts the terminals the panel shows only into the order of the strip: behind the one before them in their row, else
/// before the first after them; a row without a terminal of the diagrams at the end. The new ones are returned.
pub(super) fn add_from_panel(order: &mut Vec<String>, panel: &[PanelTerminal]) -> Vec<String> {
    let mut known: HashSet<String> = order.iter().cloned().collect();
    let mut rows: BTreeMap<(i64, i64), Vec<&PanelTerminal>> = BTreeMap::new();
    for t in panel.iter().filter(|t| !t.number.is_empty()) {
        rows.entry((t.page, t.at.1.round_ties_even() as i64)).or_default().push(t);
    }
    let mut added = Vec::new();
    for mut row in rows.into_values() {
        row.sort_by(|a, b| a.at.0.total_cmp(&b.at.0));
        let sequence: Vec<(&String, bool)> = row.iter().filter(|t| t.in_diagram || known.insert(t.number.clone())).map(|t| (&t.number, !t.in_diagram)).collect();
        let stands = |order: &[String], n: &String| order.iter().position(|o| o == n);
        let mut before: Option<String> = None;
        let mut waiting: Vec<String> = Vec::new();
        for (n, new) in sequence {
            if new {
                added.push(n.clone());
                match before.as_ref().and_then(|b| stands(order, b)) {
                    Some(i) => {
                        order.insert(i + 1, n.clone());
                        before = Some(n.clone());
                    }
                    None => waiting.push(n.clone()),
                }
            } else if let Some(i) = stands(order, n) {
                if before.is_none() {
                    order.splice(i..i, waiting.drain(..));
                }
                before = Some(n.clone());
            }
        }
        order.append(&mut waiting);
    }
    added
}

fn part(p: &Part, profile: bool) -> Value {
    let mut out = json!({ "number": p.number, "type_number": p.kind, "order_number": p.number, "manufacturer": p.manufacturer, "description": p.description });
    let mut values = p.values.clone();
    if !p.note.is_empty() {
        out["note"] = p.note.clone().into();
    }
    if p.weight != 0.0 {
        out["weight"] = p.weight.into();
    }
    if let Some([top, group, sub]) = p.group {
        (out["top_group"], out["group"]) = (top.into(), group.into());
        if !sub.is_empty() {
            out["subgroup"] = sub.into();
        }
    }
    if !values.is_empty() {
        let all: Vec<String> = values.iter().map(|(k, v)| format!("{k}={}", shown(v))).collect();
        out["tech_data"] = all.join("; ").chars().take(4000).collect::<String>().into();
    }
    for (name, own, size) in [("width", "Schrankbreite", p.size.0), ("height", "Schrankhoehe", p.size.1), ("depth", "Schranklaenge", p.size.2)] {
        if size != 0.0 && profile {
            values.insert(own.into(), size.into());
        } else if size != 0.0 {
            out[name] = size.into();
        }
    }
    if !values.is_empty() {
        out["source_data"] = json!({ "wscad": values });
    }
    let links: Vec<Value> = p.documents.iter().filter(|d| {
        let d = d.to_lowercase();
        d.starts_with("http://") || d.starts_with("https://")
    }).take(64).map(|d| json!({ "kind": "Other", "url": d.chars().take(2048).collect::<String>() })).collect();
    if !links.is_empty() {
        out["links"] = links.into();
    }
    out
}

