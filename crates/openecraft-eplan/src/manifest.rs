//! The database of an export archive (`.epdz`, 7-Zip): `manifest.db`.
//!
//! Table `package` has one row per object (project, page, function, connection, …) and `property` its values by
//! property number or name and index; `item` names the files of an object. Property 2000 is the identification of the
//! object, `<database>/<class>/<number>/<variant>`: of the classes 17 is a function, 59 a core, 70 an interruption
//! point, 173 a duct, 174 a busbar, 178 a rail, 179 a cabinet, 180 a placed part, 203 a way of the topology.
//! Nothing is made up here: what the source leaves out stays empty.

use openecraft_i18n::{tr, tr_fmt};
use crate::archive::Files;
use openecraft_import::sqlite::{Database, Table, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Property numbers.
mod id {
    pub const OBJECT: i64 = 2000;
    pub const FULL_TAG: i64 = 20001;
    pub const DEVICE: i64 = 20006;
    pub const DEFINITION_NAME: i64 = 20026;
    pub const TECHNICAL: i64 = 20027;
    pub const TERMINAL: i64 = 20030;
    pub const FUNCTION_TEXT: i64 = 20031;
    pub const POINTS: i64 = 20038;
    pub const CABLE_TYPE: i64 = 20040;
    pub const CABLE_CORES: i64 = 20042;
    pub const CABLE_SECTION: i64 = 20043;
    pub const REMARK: i64 = 20045;
    pub const PART: i64 = 20100;
    pub const PART_VARIANT: i64 = 20101;
    pub const PART_COUNT: i64 = 20102;
    pub const MAIN: i64 = 20122;
    pub const DEFINITION: i64 = 20188;
    pub const PART_NAME: i64 = 20193;
    pub const SHOWN_TAG: i64 = 20215;
    pub const ORDER_NUMBER: i64 = 20919;
    pub const SECTION: i64 = 31002;
    pub const LENGTH: i64 = 31003;
    pub const COLOUR: i64 = 31004;
    pub const POTENTIAL_KIND: i64 = 31006;
    pub const SECTION_TEXT: i64 = 31007;
    pub const WIRE_NUMBER: i64 = 31011;
    pub const FROM: i64 = 31019;
    pub const TO: i64 = 31020;
    pub const CONNECTION_PART: i64 = 31048;
    pub const END_FROM: i64 = 31051;
    pub const END_TO: i64 = 31052;
    pub const OF_CABLE: i64 = 31058;
    pub const SECTION_UNIT: i64 = 31060;
    pub const ROUTE: i64 = 31095;
    pub const POTENTIAL: i64 = 33003;
}

/// Function definition: category, group and number.
pub type Definition = [u32; 3];

/// The values of an object by property number, or by name where the source has no number, in the order of their index.
#[derive(Clone, Debug, Default)]
pub struct Properties {
    numbered: BTreeMap<i64, Vec<(Option<i64>, String)>>,
    named: BTreeMap<String, Vec<(Option<i64>, String)>>,
}

impl Properties {
    /// The first value.
    pub fn get(&self, id: i64) -> &str {
        self.numbered.get(&id).map_or("", |v| &v[0].1)
    }

    pub fn trimmed(&self, id: i64) -> String {
        self.get(id).trim().to_string()
    }

    pub fn named(&self, name: &str) -> &str {
        self.named.get(name).map_or("", |v| &v[0].1)
    }

    pub fn all(&self, id: i64) -> impl Iterator<Item = &str> {
        self.numbered.get(&id).into_iter().flatten().map(|v| v.1.as_str())
    }

    pub fn all_named(&self, name: &str) -> impl Iterator<Item = &str> {
        self.named.get(name).into_iter().flatten().map(|v| v.1.as_str())
    }

    /// The first value of each numbered property.
    pub fn numbered(&self) -> impl Iterator<Item = (i64, &str)> {
        self.numbered.iter().map(|(&id, v)| (id, v[0].1.as_str()))
    }

    /// The values of a property at the indexes `of` has, empty where there is none: a value left out would move the
    /// others to the wrong part.
    fn beside(&self, id: i64, of: i64) -> Vec<String> {
        let values = self.numbered.get(&id).map_or(&[][..], Vec::as_slice);
        let at = |index: Option<i64>| values.iter().rev().find(|v| v.0 == index).map(|v| v.1.trim().to_string()).unwrap_or_default();
        self.numbered.get(&of).into_iter().flatten().map(|v| at(v.0)).collect()
    }
}

#[derive(Clone, Debug, Default)]
pub struct Page {
    pub name: String,
    /// The path of its drawing in the archive.
    pub drawing: Option<String>,
    /// Structure: higher-level function, the one above, mounting location, kind of document.
    pub function: String,
    pub higher_function: String,
    pub location: String,
    pub document: String,
    pub number: String,
    pub full_name: String,
    pub title: String,
    pub kind: String,
    pub properties: Properties,
    /// The objects on it, as their identifications.
    pub functions: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Function {
    /// Its row.
    pub row: i64,
    pub class: u32,
    pub number: u64,
    /// Full device tag, with the connection point behind `:`.
    pub tag: String,
    pub device: String,
    pub shown_tag: String,
    pub definition: Definition,
    pub definition_name: String,
    pub main: bool,
    pub points: Vec<String>,
    pub terminal: String,
    pub text: String,
    pub technical: String,
    pub parts: Vec<PlacedPart>,
    pub colour: String,
    pub interruption: bool,
    pub properties: Properties,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlacedPart {
    pub number: String,
    pub order_number: String,
    pub name: String,
    pub count: String,
    pub variant: String,
}

#[derive(Clone, Debug, Default)]
pub struct Connection {
    pub row: i64,
    pub from: String,
    pub to: String,
    pub colour: String,
    /// Cross-section with its unit, from the connection itself, never from the type of its cable.
    pub section: String,
    pub section_mm2: Option<f64>,
    pub length: String,
    pub potential: String,
    pub potential_kind: String,
    pub wire_number: String,
    pub cable: String,
    pub of_cable: bool,
    /// Its core; empty where it is not settled which of several of one colour it is.
    pub core: String,
    pub core_open: bool,
    pub definition: Definition,
    pub route: String,
    pub ends: [String; 2],
    pub properties: Properties,
}

#[derive(Clone, Debug, Default)]
pub struct Cable {
    pub kind: String,
    pub cores_text: String,
    pub section_text: String,
    pub part: String,
    /// Rows of its definitions and cores, places of its connections.
    pub definitions: Vec<i64>,
    pub core_objects: Vec<i64>,
    pub connections: Vec<usize>,
    /// Its cores: the colour, of several the second one as `BK#2`.
    pub cores: Vec<String>,
    /// Connections (their rows) which may be any of these cores.
    pub open: BTreeMap<i64, Vec<String>>,
}

#[derive(Clone, Debug, Default)]
pub struct Bridge {
    pub strip: String,
    pub terminals: [String; 2],
    /// Place of the connection.
    pub connection: usize,
    pub wire: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Structure {
    pub full_name: String,
    pub name: String,
    pub description: String,
    pub kind: String,
}

/// An installation space.
#[derive(Clone, Debug, Default)]
pub struct Space {
    pub number: Option<u64>,
    pub name: String,
    pub location: String,
    pub shown: String,
    /// The path of its 3D file in the archive.
    pub file: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Manifest {
    pub project: Properties,
    pub project_name: String,
    pub pages: Vec<Page>,
    /// Functions, cores, placed parts and interruption points, in the order of their rows.
    pub functions: Vec<Function>,
    pub connections: Vec<Connection>,
    pub connections_without_ends: usize,
    pub cables: BTreeMap<String, Cable>,
    pub strips: BTreeMap<String, Vec<String>>,
    pub bridges: Vec<Bridge>,
    pub structures: Vec<Structure>,
    pub spaces: Vec<Space>,
    /// Names of files the archive has several times: the manifest names a file without its folder.
    pub ambiguous_files: BTreeSet<String>,
}

fn text(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::Integer(v) => v.to_string(),
        Value::Real(v) => v.to_string(),
        Value::Text(b) | Value::Blob(b) => String::from_utf8(b.clone()).unwrap_or_else(|_| openecraft_core::charset::windows_1252(b)),
    }
}

fn integer(v: &Value) -> Option<i64> {
    match v {
        Value::Integer(v) => Some(*v),
        Value::Null => None,
        v => text(v).trim().parse().ok(),
    }
}

/// The columns of these names of each row.
fn columns<'a, const N: usize>(t: &'a Table, names: [&str; N]) -> Result<impl Iterator<Item = [&'a Value; N]>, String> {
    let mut at = [0; N];
    for (at, name) in at.iter_mut().zip(names) {
        *at = t.columns.iter().position(|c| c.eq_ignore_ascii_case(name)).ok_or_else(|| tr_fmt!("manifest.db: the column {} is missing", name))?;
    }
    Ok(t.rows.iter().map(move |r| at.map(|c| &r[c])))
}

/// `Id/17/28300/0` → class and number.
fn object(s: &str) -> Option<(u32, u64)> {
    let mut parts = s.split('/').skip(1);
    Some((parts.next()?.parse().ok()?, parts.next()?.parse().ok()?))
}

fn definition(s: &str) -> Definition {
    let mut parts = s.split('/').map(|p| p.parse().unwrap_or(0));
    [(); 3].map(|()| parts.next().unwrap_or(0))
}

/// A structure identifier without the sign of its aspect.
pub(crate) fn bare(s: &str) -> String {
    s.trim_start_matches(['=', '+', '&', '#']).trim().to_string()
}

fn is_number(s: &str) -> bool {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    match s.split_once('.') {
        Some((a, b)) => digits(a) && digits(b),
        None => digits(s),
    }
}

/// Cross-section of a connection and its value in mm².
fn section(p: &Properties) -> (String, Option<f64>) {
    let clean = |id| p.get(id).trim().replace('\u{FFFD}', "²");
    let (raw, unit, words) = (clean(id::SECTION), clean(id::SECTION_UNIT), clean(id::SECTION_TEXT));
    let number = raw.replace(',', ".");
    if is_number(&number) {
        return match unit.as_str() {
            "" | "mm²" | "mm2" => (format!("{number} mm²"), number.parse().ok()),
            // A hose of 10 mm, or AWG.
            _ => (format!("{number} {unit}"), None),
        };
    }
    if !raw.is_empty() {
        return (format!("{raw} {unit}").trim().into(), None);
    }
    let words = words.replace(',', ".");
    let value = words.strip_suffix("mm²").map(str::trim).filter(|v| is_number(v)).and_then(|v| v.parse().ok());
    (words, value)
}

/// The rows of the database by object.
struct Rows<'a> {
    files: &'a Files,
    /// Kind, name and properties of the objects.
    objects: BTreeMap<i64, (String, String, Properties)>,
    items: HashMap<i64, Vec<String>>,
    ambiguous: BTreeSet<String>,
}

impl Rows<'_> {
    fn of_kind<'b>(&'b self, kind: &'b str) -> impl Iterator<Item = (i64, &'b str, &'b Properties)> {
        self.objects.iter().filter(move |(_, o)| o.0 == kind).map(|(&row, o)| (row, o.1.as_str(), &o.2))
    }

    /// The file a link of the manifest means: it names only the file, so a name in several folders means none.
    fn file(&self, link: &str, ambiguous: &mut BTreeSet<String>) -> Option<String> {
        let link = link.replace('\\', "/").to_lowercase();
        if self.files.get(&link).is_some() {
            return Some(link);
        }
        let name = link.rsplit('/').next()?;
        let mut found = self.files.paths().filter(|p| p.rsplit('/').next() == Some(name));
        let first = found.next()?;
        if found.next().is_some() {
            ambiguous.insert(name.to_string());
            return None;
        }
        Some(first.to_string())
    }

    fn pages(&self, ambiguous: &mut BTreeSet<String>) -> Vec<Page> {
        let mut out = Vec::new();
        for (row, name, p) in self.of_kind("page") {
            let mut drawing = None;
            for link in self.items.get(&row).into_iter().flatten().filter(|l| l.to_lowercase().ends_with(".svg")) {
                drawing = self.file(link, ambiguous).or(drawing);
                if link[..link.len() - 4].eq_ignore_ascii_case(name) {
                    break;
                }
            }
            let drawing = drawing.or_else(|| self.file(&format!("{name}.svg"), ambiguous));
            let first = |ids: &[i64]| ids.iter().map(|&id| p.get(id)).find(|v| !v.is_empty()).map(bare).unwrap_or_default();
            out.push(Page {
                name: name.into(),
                drawing,
                function: first(&[1140, 1440]),
                higher_function: first(&[1340]),
                location: first(&[1240]),
                document: first(&[1540]),
                number: p.get(11000).into(),
                full_name: p.get(11009).into(),
                title: p.get(11011).into(),
                kind: p.get(11017).into(),
                functions: ["functions", "interruptionpoints"].iter().flat_map(|n| p.all_named(n)).map(str::to_string).collect(),
                properties: p.clone(),
            });
        }
        out
    }

    fn functions(&self) -> Vec<Function> {
        let of = |kind| self.of_kind(kind).map(move |(row, _, p)| (kind == "interruptionpoint", row, p));
        let mut out: Vec<Function> = of("function")
            .chain(of("interruptionpoint"))
            .map(|(interruption, row, p)| {
                let (class, number) = object(p.get(id::OBJECT)).unwrap_or((0, row as u64));
                let numbers = p.all(id::PART).map(|n| n.trim().to_string());
                let mut names = p.beside(id::PART_NAME, id::PART).into_iter();
                let mut orders = p.beside(id::ORDER_NUMBER, id::PART).into_iter();
                let mut counts = p.beside(id::PART_COUNT, id::PART).into_iter();
                let mut variants = p.beside(id::PART_VARIANT, id::PART).into_iter();
                let mut next = |number| PlacedPart {
                    number,
                    order_number: orders.next().unwrap_or_default(),
                    name: names.next().unwrap_or_default(),
                    count: counts.next().unwrap_or_default(),
                    variant: variants.next().unwrap_or_default(),
                };
                Function {
                    row,
                    class,
                    number,
                    tag: p.trimmed(id::FULL_TAG),
                    device: p.trimmed(id::DEVICE),
                    shown_tag: p.trimmed(id::SHOWN_TAG),
                    definition: definition(p.get(id::DEFINITION)),
                    definition_name: p.get(id::DEFINITION_NAME).into(),
                    main: p.get(id::MAIN) == "1",
                    points: p.get(id::POINTS).split(';').map(str::trim).filter(|n| !n.is_empty()).map(str::to_string).collect(),
                    terminal: p.trimmed(id::TERMINAL),
                    text: p.trimmed(id::FUNCTION_TEXT),
                    technical: p.trimmed(id::TECHNICAL),
                    parts: numbers.map(&mut next).collect(),
                    colour: p.trimmed(id::COLOUR),
                    interruption,
                    properties: p.clone(),
                }
            })
            .collect();
        out.sort_by_key(|f| f.row);
        out
    }

    /// The connections, and how many have neither end.
    fn connections(&self) -> (Vec<Connection>, usize) {
        let mut without = 0;
        let mut out = Vec::new();
        for (row, _, p) in self.of_kind("mergedconnection") {
            let (from, to) = (p.trimmed(id::FROM), p.trimmed(id::TO));
            if from.is_empty() && to.is_empty() {
                without += 1;
                continue;
            }
            let (section, section_mm2) = section(p);
            let first = |ids: [i64; 2]| ids.iter().map(|&id| p.trimmed(id)).find(|v| !v.is_empty()).unwrap_or_default();
            out.push(Connection {
                row,
                from,
                to,
                colour: p.trimmed(id::COLOUR),
                section,
                section_mm2,
                length: p.trimmed(id::LENGTH),
                potential: first([id::POTENTIAL, id::REMARK]),
                potential_kind: potential_kind(p.get(id::POTENTIAL_KIND)),
                wire_number: p.trimmed(id::WIRE_NUMBER),
                // Only signs of a structure are no cable.
                cable: Some(p.trimmed(id::DEVICE)).filter(|c| c != "-" && !c.ends_with(['+', '='])).unwrap_or_default(),
                of_cable: p.get(id::OF_CABLE) == "1",
                definition: definition(p.get(id::DEFINITION)),
                route: p.trimmed(id::ROUTE),
                ends: [p.trimmed(id::END_FROM), p.trimmed(id::END_TO)],
                properties: p.clone(),
                ..Default::default()
            });
        }
        (out, without)
    }
}

/// Kind of a potential, by the order of EPLAN's list; an unknown number stays with `?`.
fn potential_kind(s: &str) -> String {
    const KINDS: [&str; 9] = ["", "L", "N", "PE", "PEN", "+", "M", "-", "SH"];
    match s.parse::<usize>() {
        Ok(n) => KINDS.get(n).map_or_else(|| format!("?{n}"), |k| k.to_string()),
        Err(_) => String::new(),
    }
}

/// Number per name: the first keeps it, the next is `name#2`.
fn numbered(seen: &mut HashMap<String, usize>, name: &str) -> String {
    let name = if name.is_empty() { "?" } else { name };
    let n = seen.entry(name.to_string()).or_default();
    *n += 1;
    if *n == 1 { name.to_string() } else { format!("{name}#{n}") }
}

impl Manifest {
    pub fn read(files: &Files) -> Result<Manifest, String> {
        let mut found = files.paths().filter(|p| p.rsplit('/').next() == Some("manifest.db"));
        let path = found.next().ok_or(tr("manifest.db is missing: not an EPLAN export archive (.epdz)"))?;
        if found.next().is_some() {
            return Err(tr("the archive has several EPLAN exports: import them one by one").into());
        }
        let db = Database::open(files.get(path).unwrap_or_default(), None).map_err(|e| format!("manifest.db: {e}"))?;
        let table = |name: &str| db.table(name).map_err(|e| format!("manifest.db: {e}"));
        let missing = |name| tr_fmt!("manifest.db: the table {} is missing", name);
        let mut rows = Rows { files, objects: BTreeMap::new(), items: HashMap::new(), ambiguous: BTreeSet::new() };
        for [row, kind, name] in columns(&table("package")?.ok_or_else(|| missing("package"))?, ["id", "type", "name"])? {
            if let Some(row) = integer(row) {
                rows.objects.insert(row, (text(kind), text(name), Properties::default()));
            }
        }
        for [row, name, number, index, value] in columns(&table("property")?.ok_or_else(|| missing("property"))?, ["packageid", "propname", "propid", "propindex", "value"])? {
            let value = text(value);
            let Some(object) = integer(row).and_then(|r| rows.objects.get_mut(&r)).filter(|_| !value.is_empty()) else { continue };
            let values = match integer(number) {
                Some(n) => object.2.numbered.entry(n).or_default(),
                None => object.2.named.entry(text(name)).or_default(),
            };
            values.push((integer(index), value));
        }
        for (_, _, p) in rows.objects.values_mut() {
            p.numbered.values_mut().chain(p.named.values_mut()).for_each(|v| v.sort_by_key(|v| v.0));
        }
        if let Some(items) = table("item")? {
            for [row, link] in columns(&items, ["packageid", "locator"])? {
                if let Some(row) = integer(row) {
                    rows.items.entry(row).or_default().push(text(link));
                }
            }
        }
        let mut ambiguous = std::mem::take(&mut rows.ambiguous);
        let mut m = Manifest { pages: rows.pages(&mut ambiguous), functions: rows.functions(), ..Default::default() };
        if let Some((_, name, p)) = rows.of_kind("project").next() {
            m.project_name = Some(p.get(10000)).filter(|n| !n.is_empty()).unwrap_or(name).to_string();
            m.project = p.clone();
        }
        (m.connections, m.connections_without_ends) = rows.connections();
        m.read_cables();
        m.read_strips();
        for (_, _, p) in rows.of_kind("location") {
            let first = |id, name| Some(p.get(id)).filter(|v| !v.is_empty()).unwrap_or(p.named(name)).to_string();
            m.structures.push(Structure { name: first(1001, "fullname"), description: first(1002, "description"), full_name: first(1003, "fullnamewithprefix"), kind: first(1004, "typename") });
        }
        for (row, name, p) in rows.of_kind("installationspace") {
            let mut links = rows.items.get(&row).into_iter().flatten();
            let file = links.rfind(|l| l.to_lowercase().ends_with(".e3d")).and_then(|l| rows.file(l, &mut ambiguous));
            m.spaces.push(Space {
                number: object(p.get(id::OBJECT)).map(|o| o.1),
                name: Some(p.get(36018)).filter(|n| !n.is_empty()).unwrap_or(name).to_string(),
                location: bare(p.get(36452)),
                shown: p.get(36454).into(),
                file,
            });
        }
        m.ambiguous_files = ambiguous;
        Ok(m)
    }

    fn read_cables(&mut self) {
        for f in &self.functions {
            let [kind, cores, section] = [id::CABLE_TYPE, id::CABLE_CORES, id::CABLE_SECTION].map(|id| f.properties.trimmed(id));
            if f.class == 17 && !(kind.is_empty() && cores.is_empty()) && !f.tag.is_empty() && !f.tag.contains(':') {
                let cable = self.cables.entry(f.tag.clone()).or_default();
                let part = f.parts.first().map(|p| p.number.clone()).unwrap_or_default();
                for (to, from) in [(&mut cable.kind, kind), (&mut cable.cores_text, cores), (&mut cable.section_text, section), (&mut cable.part, part)] {
                    if to.is_empty() {
                        *to = from;
                    }
                }
                cable.definitions.push(f.row);
            } else if f.class == 59 && !f.tag.is_empty() {
                self.cables.entry(f.tag.clone()).or_default().core_objects.push(f.row);
            }
        }
        for (i, c) in self.connections.iter().enumerate() {
            if !c.cable.is_empty() && (c.of_cable || self.cables.contains_key(&c.cable)) {
                self.cables.entry(c.cable.clone()).or_default().connections.push(i);
            }
        }
        let functions: HashMap<i64, &Function> = self.functions.iter().map(|f| (f.row, f)).collect();
        for cable in self.cables.values_mut() {
            let mut seen = HashMap::new();
            cable.cores = cable.core_objects.iter().map(|row| numbered(&mut seen, &functions[row].colour)).collect();
            let mut seen = HashMap::new();
            for &c in &cable.connections {
                let c = &mut self.connections[c];
                c.core = numbered(&mut seen, &c.colour);
            }
            same_colour(cable, &mut self.connections, &functions);
        }
    }

    fn read_strips(&mut self) {
        let mut terminals = HashMap::new();
        for f in self.functions.iter().filter(|f| f.class == 17 && matches!(f.definition[0], 100 | 101)) {
            let Some((strip, number)) = f.tag.rsplit_once(':') else { continue };
            terminals.insert(f.tag.as_str(), (strip, number));
            let number = if f.terminal.is_empty() { number } else { &f.terminal };
            let strip = self.strips.entry(strip.to_string()).or_default();
            if !strip.iter().any(|n| n == number) {
                strip.push(number.to_string());
            }
        }
        // Bridges by the definition of the connection: 5 to 8 of 4/1 are bridges, 9 is one of wire. That it joins two
        // terminals of one strip alone proves nothing: a core may do that.
        for (i, c) in self.connections.iter().enumerate() {
            let (Some(a), Some(b), [4, 1, 5..=9]) = (terminals.get(c.from.as_str()), terminals.get(c.to.as_str()), c.definition) else { continue };
            if a.0 == b.0 && a.1 != b.1 {
                self.bridges.push(Bridge { strip: a.0.into(), terminals: [a.1, b.1].map(str::to_string), connection: i, wire: c.definition[2] == 9 });
            }
        }
    }
}

/// Several cores of one colour: the colour does not say which of them a connection is. The part of the connection does
/// if it is that of just one of them, and what is left over if it is one connection and one core. Else it stays open.
fn same_colour(cable: &mut Cable, connections: &mut [Connection], functions: &HashMap<i64, &Function>) {
    let mut colours: BTreeMap<&str, Vec<(String, i64)>> = BTreeMap::new();
    for (&row, name) in cable.core_objects.iter().zip(&cable.cores) {
        colours.entry(&functions[&row].colour).or_default().push((name.clone(), row));
    }
    for (colour, cores) in colours.into_iter().filter(|(_, cores)| cores.len() > 1) {
        let of_colour: Vec<usize> = cable.connections.iter().copied().filter(|&c| connections[c].colour == colour).collect();
        let mut settled: BTreeMap<usize, &str> = BTreeMap::new();
        for &c in &of_colour {
            let part = connections[c].properties.trimmed(id::CONNECTION_PART);
            let has = |row: &i64| functions[row].parts.iter().any(|p| p.number == part) || functions[row].properties.all(id::ORDER_NUMBER).any(|n| n.trim() == part);
            let mut fits = cores.iter().filter(|(_, row)| !part.is_empty() && has(row));
            if let (Some((name, _)), None) = (fits.next(), fits.next()) {
                settled.insert(c, name);
            }
        }
        let distinct = settled.values().collect::<BTreeSet<_>>().len() == settled.len();
        let open: Vec<usize> = of_colour.iter().copied().filter(|c| !settled.contains_key(c)).collect();
        let left: Vec<&str> = cores.iter().map(|c| c.0.as_str()).filter(|n| !settled.values().any(|s| s == n)).collect();
        if let ([c], [name], true) = (&open[..], &left[..], distinct && of_colour.len() == cores.len()) {
            settled.insert(*c, name);
        }
        for c in of_colour {
            let connection = &mut connections[c];
            connection.core = settled.get(&c).map(|s| s.to_string()).unwrap_or_default();
            connection.core_open = connection.core.is_empty();
            if connection.core_open {
                cable.open.insert(connection.row, cores.iter().map(|c| c.0.clone()).collect());
            }
        }
    }
}

#[cfg(test)]
mod tests;
