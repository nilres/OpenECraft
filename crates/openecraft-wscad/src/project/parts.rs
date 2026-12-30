//! Parts from the symbols and the part database of the project (`article.db`).

use super::*;
use serde_json::Value as Json;

/// Properties with further parts of a symbol.
const FURTHER: std::ops::RangeInclusive<i64> = 562..=571;
/// The property of a part that names its documents.
const DOCUMENTS: i64 = 47;

#[derive(Clone, Debug, Default, Serialize)]
pub struct Part {
    pub number: String,
    pub manufacturer: String,
    pub description: String,
    pub kind: String,
    pub note: String,
    pub values: BTreeMap<String, Json>,
    /// Width, height and depth; 0: not known.
    pub size: (f64, f64, f64),
    pub weight: f64,
    /// Top group, group and subgroup of the product groups of the program.
    pub group: Option<[&'static str; 3]>,
    /// The group follows from a name, not from the kind of a symbol.
    pub group_assumed: bool,
    pub documents: Vec<String>,
}

/// A part as `article.db` holds it.
#[derive(Default)]
struct Stored {
    manufacturer: String,
    values: Vec<(String, Json)>,
    size: Option<(f64, f64, f64)>,
    attributes: Vec<(i64, String, String)>,
}

impl Stored {
    fn text(&self, names: &[&str]) -> String {
        names.iter().filter_map(|n| self.values.iter().find(|(k, _)| k == n)).map(|(_, v)| shown(v)).find(|v| !v.is_empty()).unwrap_or_default()
    }

    /// The first of the descriptions, however the database writes the name of its column.
    fn description(&self, n: u8) -> String {
        self.text(&[&format!("artBEZEICHNUNG{n}"), &format!("artBezeichnung{n}")])
    }
}

/// A value as a text.
pub fn shown(v: &Json) -> String {
    match v {
        Json::Null => String::new(),
        Json::String(s) => s.clone(),
        Json::Number(n) => n.as_i64().map_or_else(|| format!("{:?}", n.as_f64().unwrap_or(0.0)), |i| i.to_string()),
        v => v.to_string(),
    }
}

fn json(v: &Value) -> Json {
    match v {
        Value::Null => Json::Null,
        Value::Integer(i) => (*i).into(),
        Value::Real(f) => (*f).into(),
        Value::Text(b) | Value::Blob(b) => decode(b).into(),
    }
}

/// Letters and digits only.
fn plain(name: &str) -> String {
    name.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_uppercase()).collect()
}

fn same_manufacturer(a: &str, b: &str) -> bool {
    let (a, b) = (plain(a), plain(b));
    a.is_empty() || b.is_empty() || a.contains(&b) || b.contains(&a)
}

/// The first number in a text.
pub fn number_in(t: &str) -> f64 {
    let rest = &t[t.find(|c: char| c.is_ascii_digit()).unwrap_or(t.len())..];
    let whole = rest.bytes().take_while(u8::is_ascii_digit).count();
    let decimals = rest[whole..].strip_prefix(['.', ',']).map_or(0, |r| r.bytes().take_while(u8::is_ascii_digit).count());
    let end = if decimals > 0 { whole + 1 + decimals } else { whole };
    rest[..end].replace(',', ".").parse().unwrap_or(0.0)
}

pub(super) struct Further {
    pub(super) number: String,
    /// `None`: not said or not readable.
    pub(super) count: Option<i64>,
    pub(super) text: String,
    pub(super) manufacturer: String,
    pub(super) more: String,
}

/// `@@V6.1@@count@@number@@<P id="T">texts</P>@@manufacturer@@more`; another value is a number only.
pub(super) fn further(v: &str) -> Option<Further> {
    let v = v.trim();
    if !v.starts_with("@@") {
        return Some(v).filter(|v| !v.is_empty()).map(|v| Further { number: v.into(), count: None, text: String::new(), manufacturer: String::new(), more: String::new() });
    }
    let t: Vec<&str> = v.split("@@").collect();
    let part = |i: usize| t.get(i).map_or("", |p| p.trim());
    let count = part(2).replace(',', ".").parse::<f64>().ok().filter(|f| *f >= 0.0 && f.fract() == 0.0).map(|f| f as i64);
    let texts: Vec<(&str, &str)> = part(4).split("<T id=\"").skip(1).filter_map(|p| p.split_once("\">")).filter(|(l, _)| l.len() == 2 && l.bytes().all(|c| c.is_ascii_uppercase())).filter_map(|(l, r)| Some((l, r.split_once('<').filter(|r| r.1.starts_with("/T>"))?.0))).collect();
    let text = |l: &str| texts.iter().rev().find(|t| t.0 == l && !t.1.is_empty());
    let text = text("DE").or_else(|| text("EN")).or(texts.first()).map_or("", |t| t.1).trim();
    Some(Further { number: part(3).into(), count, text: text.into(), manufacturer: part(5).into(), more: part(6).into() }).filter(|f| !f.number.is_empty())
}

/// Groups by a name: alternatives in lower case, with `=` whole words.
const GROUP_BY_NAME: [(&str, &str, &str); 33] = [
    ("filterlüfter|filterluefter", "Mounting", "Filter fan"),
    ("austrittsfilter", "Mounting", "Outlet filter"),
    ("filterregel|filter-regel|wartungsger", "Fluid power components", "Service unit"),
    ("cu320|steuereinheit", "Drives", ""),
    ("automationdrive|sinamics|=vlt|frequenzumrichter|umrichter|=drive|line module|motor module", "Drives", "Frequency converter"),
    ("stromwandler", "Measuring instruments", "Current transformer"),
    ("hilfsschalter|hilfskontakt", "Safety devices", "Auxiliary switch"),
    ("sicherungssockel|sicherungslasttrenn|lasttrenn", "Safety devices", "Fuse"),
    ("lichtschranke|lichtgitter|lichtvorhang", "Sensors, switches, pushbuttons", ""),
    ("pnoz|sicherheitsrelais|sicherheitsschalt", "Relays, contactors", "Safety relay"),
    ("zeitrelais", "Relays, contactors", "Timer relay"),
    ("schütz|schuetz", "Relays, contactors", "Power contactor"),
    ("relais", "Relays, contactors", "Relay"),
    ("motorschutz", "Safety devices", "Motor protection switch"),
    ("=fi|fi-|fi/|fi |rcbo|fehlerstrom", "Safety devices", "Residual current device"),
    ("sicherung", "Safety devices", "Fuse"),
    ("automat|schutzschalter|leistungsschalter|=mcb", "Safety devices", "Circuit breaker"),
    ("notaus|not-aus|nothalt|not-halt", "Sensors, switches, pushbuttons", "Emergency stop"),
    ("näherung|naeherung|initiator", "Sensors, switches, pushbuttons", "Proximity sensor"),
    ("druckschalter", "Sensors, switches, pushbuttons", "Pressure switch"),
    ("positionsschalter|endschalter", "Sensors, switches, pushbuttons", "Position switch"),
    ("taster", "Sensors, switches, pushbuttons", "Pushbutton"),
    ("schalter|sensor", "Sensors, switches, pushbuttons", ""),
    ("sitop|netzgerät|netzgeraet|stromversorgung|netzteil", "Power supplies, transformers", "Power supply"),
    ("usv", "Power supplies, transformers", ""),
    ("sanftanlauf|sanftstarter", "Drives", "Soft starter"),
    ("motor", "Motors", ""),
    ("leucht|lampe", "Signal devices", "Indicator lamp"),
    ("hupe|signals", "Signal devices", ""),
    ("ventil", "Valves", ""),
    ("zylinder", "Fluid power components", "Cylinder"),
    ("klemme", "Terminals", ""),
    ("cpu|simatic|=sps|eingabe|ausgabe|eingänge|ausgänge", "PLC", ""),
];

fn group_by_name(text: &str) -> Option<(&'static str, &'static str)> {
    let t = text.to_lowercase();
    let words = t.split(|c: char| !c.is_alphanumeric() && c != '_');
    let fits = |p: &str| p.strip_prefix('=').map_or_else(|| t.contains(p), |w| words.clone().any(|x| x == w));
    GROUP_BY_NAME.iter().find(|g| g.0.split('|').any(&fits)).map(|g| (g.1, g.2))
}

impl Reader<'_> {
    fn stored(&self) -> HashMap<String, Stored> {
        let Some(db) = self.files.get("article.db").and_then(|f| Database::open(f, self.files.get("article.db-wal")).ok()) else { return HashMap::new() };
        let table = |name: &str| db.table(name).ok().flatten().unwrap_or_default();
        let mut manufacturers = HashMap::new();
        let addresses = table("adress");
        for column in ["adrAutoValue", "adrID"] {
            manufacturers.extend(rows(&addresses).filter_map(|r| Some((r.int(column)?, r.text("adrName")))));
        }
        let mut out = HashMap::new();
        for r in rows(&table("article")) {
            let number = r.text("artNumber").trim().to_owned();
            if !number.is_empty() {
                let manufacturer = r.int("artManufacturer").and_then(|m| manufacturers.get(&m).cloned()).unwrap_or_default();
                out.insert(number, Stored { manufacturer, values: r.columns.iter().cloned().zip(r.values.iter().map(json)).collect(), ..Stored::default() });
            }
        }
        for r in rows(&table("articleAttribute")) {
            let [number, name, value] = ["attArticle", "attName", "attValue"].map(|n| r.text(n).trim().to_owned());
            if let Some(s) = out.get_mut(&number).filter(|_| !name.is_empty() && !value.is_empty()) {
                s.attributes.push((r.int("attID5x").unwrap_or(0), name, value));
            }
        }
        // The sizes for the panel, in millimetres.
        for r in rows(&table("articleCabinet")) {
            let size = |n: &str| r.real(n).filter(|&v| v > 0.0).map_or(0.0, |v| (v * 100.0).round() / 100.0);
            let depth = Some(size("cabLenght")).filter(|&d| d > 0.0).unwrap_or_else(|| size("cabLength"));
            if let Some(s) = out.get_mut(r.text("cabArticle").trim()).filter(|s| s.size.is_none() && size("cabWidth") > 0.0) {
                s.size = Some((size("cabWidth"), size("cabHeight"), depth));
            }
        }
        out
    }

    /// The part of this number, made where it is not there yet; `None` where the one there is of another manufacturer.
    fn part(&mut self, stored: &HashMap<String, Stored>, number: &str, manufacturer: &str) -> Option<&mut Part> {
        if let Some(p) = self.p.parts.get(number) {
            if !same_manufacturer(&p.manufacturer, manufacturer) {
                let place = format!("{number} ({} / {manufacturer})", p.manufacturer);
                if !self.p.findings.get("part number of two manufacturers").is_some_and(|f| f.contains(&place)) {
                    self.find("part number of two manufacturers", place);
                }
                return None;
            }
        } else {
            let mut p = new_part(number, stored.get(number));
            if !manufacturer.is_empty() {
                p.manufacturer = manufacturer.into();
            }
            self.p.parts.insert(number.into(), p);
        }
        let p = self.p.parts.get_mut(number).unwrap();
        if p.manufacturer.is_empty() {
            p.manufacturer = manufacturer.into();
        }
        Some(p)
    }

    pub(super) fn parts(&mut self) {
        let stored = self.stored();
        let mut counts: HashMap<(String, String), i64> = HashMap::new();
        // Pieces of a part at a device by the element of the source that has it.
        let mut pieces: BTreeMap<(String, String), BTreeMap<i64, i64>> = BTreeMap::new();
        let ids: Vec<i64> = self.p.functions.iter().map(|f| f.id).collect();
        for id in ids {
            let f = self.p.functions.get(id).unwrap();
            let (tag, duty, designation) = (f.tag.clone(), f.duty, f.designation.clone());
            let center = self.center_of(id);
            let element = self.is_piece(center).then_some(center);
            let mut list: Vec<(String, String, Option<Further>)> = Vec::new();
            if !f.part.is_empty() && !f.part.eq_ignore_ascii_case("bestand") {
                list.push((f.part.clone(), f.manufacturer.clone(), None));
            }
            for n in FURTHER {
                let v = self.property(center, n);
                let Some(more) = further(v) else {
                    if !v.trim().is_empty() {
                        self.find("further part without a number", if tag.is_empty() { format!("symbol {id}") } else { tag.clone() });
                    }
                    continue;
                };
                if more.count.is_none_or(|c| c == 0) {
                    self.find("further part without a quantity", format!("{tag} {}", more.number));
                }
                list.push((more.number.clone(), more.manufacturer.clone(), Some(more)));
            }
            for (number, manufacturer, _) in &list {
                let f = self.p.functions.get_mut(id).unwrap();
                if !f.parts.contains(number) {
                    f.parts.push(number.clone());
                }
                // The last one of a number is that of all.
                let more = list.iter().rev().filter(|l| l.0 == *number).find_map(|l| l.2.as_ref());
                if let Some(p) = self.part(&stored, number, manufacturer) {
                    if p.description.is_empty() {
                        p.description = more.map_or(&designation, |m| &m.text).clone();
                    }
                    if let Some(m) = more.filter(|m| !m.more.is_empty()) {
                        p.values.entry("Zusatzangabe".into()).or_insert_with(|| m.more.clone().into());
                    }
                }
                if tag.is_empty() || matches!(duty, Duty::Reference | Duty::CableCore) {
                    continue;
                }
                let device = self.p.devices.entry(tag.clone()).or_default();
                if !device.parts.iter().any(|p| p.0 == *number) {
                    device.parts.push((number.clone(), 1));
                }
                let key = (tag.clone(), number.clone());
                match more.and_then(|m| m.count) {
                    Some(0) => _ = counts.entry(key.clone()).or_insert(0),
                    Some(n) if n > 1 => {
                        let c = counts.entry(key.clone()).or_insert(1);
                        *c = n.max(*c);
                    }
                    _ => {}
                }
                if let Some(e) = element {
                    pieces.entry(key).or_default().insert(e, more.and_then(|m| m.count).unwrap_or(1));
                    // One piece for each terminal: all of them are those of the strip.
                    if more.is_none() && (duty == Duty::Terminal || self.centers.get(e).is_some_and(|c| c.kind == TERMINAL)) {
                        device.totals.insert(number.clone());
                    }
                }
            }
        }
        for (key, elements) in pieces {
            let (n, c): (i64, _) = (elements.values().sum(), counts.entry(key).or_insert(1));
            *c = n.max(*c);
        }
        for (tag, d) in &mut self.p.devices {
            for (number, count) in &mut d.parts {
                *count = counts.get(&(tag.clone(), number.clone())).copied().unwrap_or(1);
            }
        }
        for tag in self.p.cables.keys().cloned().collect::<Vec<_>>() {
            let c = self.p.cables.get_mut(&tag).unwrap();
            if c.kind.is_empty() {
                c.kind = stored.get(&c.part).map(|s| Some(s.text(&["artTypeName"])).filter(|t| !t.is_empty()).unwrap_or_else(|| s.description(1))).unwrap_or_default();
            }
            let (part, manufacturer, kind) = (c.part.clone(), c.manufacturer.clone(), c.kind.clone());
            if part.is_empty() {
                continue;
            }
            let known = self.p.parts.contains_key(&part);
            if let Some(p) = self.part(&stored, &part, &manufacturer).filter(|p| !known && p.description.is_empty()) {
                p.description = kind.clone();
            }
            let d = self.p.devices.entry(tag).or_insert_with(|| Device { description: kind, ..Device::default() });
            if !d.parts.iter().any(|p| p.0 == part) {
                d.parts.push((part, 1));
            }
        }
    }

    /// Whether the bill of materials of the program counts this element: not contacts, cores, the poles of a plug,
    /// outgoing points of a busbar and the upper levels of a terminal, which have the part of their device.
    fn is_piece(&self, center: i64) -> bool {
        self.centers.get(center).is_some_and(|c| match c.kind {
            3 | 7 | 8 | SOCKET | SHIELD | PLUG | CORE | 42 | 44 => false,
            TERMINAL => matches!(self.property(center, LEVEL).trim(), "" | "0" | "1"),
            _ => true,
        })
    }

    /// The product group: from the kind of a symbol, else from the name of the part, its device or symbol.
    pub(super) fn product_groups(&mut self) {
        let fluid: HashSet<i64> = self.p.pages.iter().filter(|p| p.file.to_lowercase().ends_with(".wsfld")).map(|p| p.id).collect();
        let descriptions: HashMap<String, String> = self.p.parts.iter().map(|(n, p)| (n.clone(), p.description.clone())).collect();
        let parts = &mut self.p.parts;
        let mut set = |number: &str, group: [&'static str; 3], assumed: bool| {
            if let Some(p) = parts.get_mut(number).filter(|p| p.group.is_none() || !assumed && p.group_assumed) {
                (p.group, p.group_assumed) = (Some(group), assumed);
            }
        };
        for c in self.p.cables.values() {
            set(&c.part, ["Electrical", "Cables", ""], false);
        }
        for item in &self.p.panel {
            match item.kind {
                ItemKind::Rail => set(&item.part, ["Mechanics", "Mounting", "Mounting rail"], false),
                ItemKind::Duct => set(&item.part, ["Mechanics", "Mounting", "Cable duct"], false),
                ItemKind::Cabinet => set(&item.part, ["Mechanics", "Mounting", "Enclosure"], false),
                _ => {}
            }
        }
        for f in self.p.functions.iter().filter(|f| !matches!(f.duty, Duty::Reference | Duty::CableCore | Duty::Graphic)) {
            let top = if fluid.contains(&f.page) { "Fluid" } else { "Electrical" };
            let sure = match f.kind {
                TERMINAL => Some(["Terminals", ""]),
                SOCKET | PLUG => Some(["Connectors", "Plug connector"]),
                CARD | CHANNEL => Some(["PLC", ""]),
                _ => None,
            };
            for number in &f.parts {
                if let Some([group, sub]) = sure {
                    set(number, [top, group, sub], false);
                } else if let Some((group, sub)) = [descriptions.get(number).map_or("", String::as_str), &f.designation, &f.name].into_iter().find_map(group_by_name) {
                    set(number, [if group == "Mounting" { "Mechanics" } else { top }, group, sub], true);
                }
            }
        }
    }
}

fn new_part(number: &str, stored: Option<&Stored>) -> Part {
    let mut p = Part { number: number.into(), ..Part::default() };
    let Some(s) = stored else { return p };
    (p.manufacturer, p.kind, p.description) = (s.manufacturer.clone(), s.text(&["artTypeName"]), s.description(1));
    p.note = Some(s.description(2).trim().to_owned()).filter(|n| n != p.description.trim()).unwrap_or_default();
    for (k, v) in &s.values {
        let empty = matches!(v, Json::Null) || v.as_str() == Some("") || v.as_f64() == Some(0.0);
        if let Some(name) = k.strip_prefix("art").filter(|n| !empty && !matches!(*n, "AutoValue" | "Number" | "BEZEICHNUNG2" | "Bezeichnung2")) {
            p.values.insert(name.into(), v.clone());
        }
    }
    p.size = s.size.unwrap_or_default();
    p.weight = number_in(&s.text(&["artWeight"]));
    for (id, name, value) in &s.attributes {
        match p.values.get(name).map(shown) {
            None => _ = p.values.insert(name.clone(), value.clone().into()),
            Some(old) if !old.split(" | ").any(|v| v == value) => _ = p.values.insert(name.clone(), format!("{old} | {value}").into()),
            Some(_) => {}
        }
        if (*id == DOCUMENTS || name == "artEXTDOKU") && !p.documents.contains(value) {
            p.documents.push(value.clone());
        }
    }
    p
}
