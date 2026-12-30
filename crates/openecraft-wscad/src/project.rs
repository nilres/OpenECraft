//! A WSCAD project: its pages with their symbols, and what the database says about them.
//!
//! The database counts the connection points of a symbol as they stand in its page file, from 1. The nets come from
//! its connections only; the drawn lines give their way over the page.

use crate::graphics::{Counts, Pin, Point, Shape};
use openecraft_import::sqlite::{Database, Table, Value};
use openecraft_base::xml::Element;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::hash::Hash;

mod cables;
mod connections;
mod functions;
mod languages;
mod pages;
mod panel;
mod parts;
mod settings;
mod terminals;
mod wiring;

pub use panel::{Item, ItemKind, LaidWire, WireEnd};
pub use parts::{number_in, shown, Part};
pub use settings::Presentation;
pub use wiring::{right_angled, Wiring};

/// The files of a project folder by their path in it.
#[derive(Default)]
pub struct Files {
    /// By the path in lower case, with `/`.
    files: BTreeMap<String, (String, Vec<u8>)>,
}

impl Files {
    /// The folder with `Database/WSCAD6.db` among the files of an archive.
    pub fn of_project(files: Vec<(String, Vec<u8>)>) -> Result<Files, String> {
        const DATABASE: &str = "database/wscad6.db";
        let files: Vec<(String, Vec<u8>)> = files.into_iter().map(|(n, d)| (n.replace('\\', "/").trim_start_matches('/').to_owned(), d)).collect();
        let roots: BTreeSet<String> = files.iter().filter_map(|(n, _)| {
            let n = n.to_lowercase();
            n.strip_suffix(DATABASE).filter(|r| r.is_empty() || r.ends_with('/')).map(str::to_owned)
        }).collect();
        let mut roots = roots.into_iter();
        let root = roots.next().ok_or("no WSCAD project in the archive (Database/WSCAD6.db is missing)")?;
        if roots.next().is_some() {
            return Err("several WSCAD projects in the archive; import them one by one".into());
        }
        let inside = files.into_iter().filter_map(|(n, d)| {
            let low = n.to_lowercase();
            let short = low.strip_prefix(&root)?.to_owned();
            let name = n.chars().rev().take(short.chars().count()).collect::<Vec<_>>().into_iter().rev().collect();
            Some((short, (name, d)))
        });
        Ok(Files { files: inside.collect() })
    }

    pub fn get(&self, path: &str) -> Option<&[u8]> {
        self.files.get(&path.to_lowercase()).map(|f| f.1.as_slice())
    }

    /// The file as it is named in the folder itself.
    fn in_root(&self, name: &str) -> Option<&(String, Vec<u8>)> {
        self.files.get(&name.to_lowercase()).filter(|_| !name.contains('/'))
    }

    /// The file a page links to: under the path as written, else by its name in the project folder or in `Graphics`.
    fn linked(&self, link: &str) -> Option<&[u8]> {
        let path = link.trim().replace('\\', "/");
        let path = path.trim_start_matches('/');
        let name = path.rsplit('/').next().filter(|n| !n.is_empty())?;
        self.get(path).or_else(|| self.get(name)).or_else(|| self.get(&format!("Graphics/{name}")))
    }
}

/// The role of a symbol in its device.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub enum Duty {
    Main,
    Auxiliary,
    Terminal,
    Reference,
    CableCore,
    Connector,
    PlcCard,
    PlcChannel,
    Shield,
    Panel,
    /// Not decided yet: the first of its device becomes the main function.
    #[default]
    Standard,
    Graphic,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Contact {
    Make,
    Break,
    Changeover,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub enum PageKind {
    #[default]
    Diagram,
    Panel,
    Graphic,
    Report,
}

/// The column division of a frame.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Columns {
    pub first: String,
    pub width: f64,
    pub left: f64,
    pub right: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Revision {
    pub number: u8,
    pub name: String,
    pub text: String,
    pub date: String,
    pub by: String,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Page {
    pub id: i64,
    pub file: String,
    pub kind: PageKind,
    pub number: String,
    pub function: String,
    pub location: String,
    pub title: String,
    pub width: f64,
    pub height: f64,
    pub fields: BTreeMap<String, String>,
    pub frame: Vec<Shape>,
    pub shapes: Vec<Shape>,
    pub revisions: Vec<Revision>,
    pub columns: Option<Columns>,
    pub left_out: Counts,
    pub pipes: usize,
    /// Linked images, and whether they were found.
    pub images: Vec<(String, bool)>,
    #[serde(skip)]
    pub drawings: Vec<Drawing>,
}

/// A linked DWG drawing.
#[derive(Clone, Debug)]
pub struct Drawing {
    pub link: String,
    pub data: Vec<u8>,
    pub millimetres: bool,
    /// `None` where the page does not say all of it.
    pub window: Option<Window>,
}

/// The part of a drawing a page shows.
#[derive(Clone, Copy, Debug)]
pub struct Window {
    /// The upper left corner on the page and the size there.
    pub at: Point,
    pub size: Point,
    /// The size and the middle in the drawing, whose y leads upwards.
    pub view: Point,
    pub center: Point,
}

/// A placed symbol.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Function {
    pub id: i64,
    pub page: i64,
    /// The kind of the symbol as the database numbers it.
    pub kind: i64,
    pub duty: Duty,
    pub tag: String,
    pub at: Point,
    pub pins: Vec<Pin>,
    pub shapes: Vec<Shape>,
    pub texts: Vec<Shape>,
    pub contact: Option<Contact>,
    pub text: String,
    pub parts: Vec<String>,
    /// The number of a terminal.
    pub terminal: String,
    pub wire_name: String,
    pub cross_reference: String,
    pub plc_address: String,
    pub name: String,
    pub part: String,
    pub manufacturer: String,
    pub designation: String,
    /// As the project names it: `digital_input`.
    pub plc_point: Option<&'static str>,
    pub plc_cpu: bool,
    pub plc_text: String,
    pub plc_comment: String,
    /// The level of a terminal as the source writes it.
    pub level: String,
    /// The same, where terminals of one number are told apart by it.
    pub level_in_name: Option<i64>,
    /// Points that are both sides of one.
    pub bridges: Vec<(usize, usize)>,
    /// Points without a name whose number would be the name of another point of the device.
    pub unnamed: BTreeSet<usize>,
    /// Half of a plug: male, and its contact.
    pub plug: Option<(bool, String)>,
    /// How far the origin was moved to the reference point of a PLC channel.
    pub origin_moved: Option<Point>,
}

/// A symbol and the index of its connection point.
pub type Node = (i64, usize);

#[derive(Clone, Debug, Default, Serialize)]
pub struct Connection {
    pub id: i64,
    pub page: i64,
    pub a: Node,
    pub b: Node,
    pub color: String,
    pub cross_section: String,
    pub potential: String,
    pub number: String,
    pub kind: String,
    pub cable: String,
    pub core: String,
    /// Between the jumper points of two terminals.
    pub jumper: bool,
    /// From the jumper point of a terminal to an arrow: half of a jumper.
    pub jumper_at_arrow: bool,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Core {
    pub id: i64,
    pub position: i64,
    pub name: String,
    pub color: String,
    pub text: String,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Cable {
    pub tag: String,
    pub kind: String,
    pub part: String,
    pub manufacturer: String,
    pub length: String,
    pub color_code: String,
    pub cores: Vec<Core>,
    pub shielded: bool,
    pub shield_ends: Option<&'static str>,
    /// The device at the shielded end and the other one.
    pub ends: Option<(String, String)>,
    pub shield_note: String,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Strip {
    pub terminals: Vec<(String, i64)>,
    pub jumpers: Vec<Vec<String>>,
    /// Level of a terminal on the one before it.
    pub levels: BTreeMap<i64, i64>,
    pub before: BTreeMap<i64, i64>,
    /// Levels that say not on which terminal: number, level, reason.
    pub open_levels: Vec<(String, i64, String)>,
    /// Level and base terminal, as the wiring of the panel says.
    pub blocks: BTreeMap<i64, (i64, i64)>,
    /// Numbers of several terminals.
    pub repeated: BTreeSet<String>,
    /// Repeated numbers that do not stand together, with their places from 1.
    pub scattered: Vec<(String, Vec<usize>)>,
    /// Number and symbols of each terminal in their order.
    pub sequence: Vec<(String, Vec<i64>)>,
    pub jumper_members: Vec<(Vec<String>, Vec<i64>)>,
    pub jumper_symbols: Vec<Vec<i64>>,
}

/// A terminal symbol of a panel page.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PanelTerminal {
    pub tag: String,
    pub number: String,
    pub page: i64,
    pub at: Point,
    /// The terminal is in a diagram too.
    pub in_diagram: bool,
    pub symbol: i64,
    pub level: i64,
    pub center: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Device {
    pub description: String,
    /// Part numbers with their quantity.
    pub parts: Vec<(String, i64)>,
    /// Parts whose quantity is that of the whole strip.
    pub totals: BTreeSet<String>,
}

/// Points of one device that are the same point drawn at several symbols.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Family {
    pub tag: String,
    pub center: i64,
    pub name: String,
    pub nodes: Vec<Node>,
    /// The source says so itself; else only where the potential is the same.
    pub direct: bool,
}

/// What the source holds and the project does not get as it was: kind and place.
pub type Findings = BTreeMap<&'static str, Vec<String>>;

#[derive(Default)]
pub struct Project {
    pub info: BTreeMap<String, String>,
    pub pages: Vec<Page>,
    pub reports: Vec<(String, String)>,
    pub functions: Functions,
    pub devices: BTreeMap<String, Device>,
    pub connections: Vec<Connection>,
    pub cables: BTreeMap<String, Cable>,
    pub strips: BTreeMap<String, Strip>,
    pub panel_terminals: Vec<PanelTerminal>,
    /// Name and kind.
    pub potentials: BTreeMap<String, &'static str>,
    /// Pairs of arrows.
    pub references: Vec<(i64, i64)>,
    pub families: Vec<Family>,
    pub parts: BTreeMap<String, Part>,
    pub panel: Vec<Item>,
    pub laid_wires: Vec<LaidWire>,
    /// Dictionary of the project, as the project holds it.
    pub languages: serde_json::Value,
    pub wiring: HashMap<i64, Wiring>,
    pub nets: Union<Node>,
    pub findings: Findings,
    /// Height of the capitals to the size of a text, where the font is known.
    pub capitals: Option<f64>,
    /// How the lines that carry the name of a potential look.
    pub presentations: BTreeMap<String, Presentation>,
}

/// The placed symbols in the order of the pages.
#[derive(Default)]
pub struct Functions {
    list: Vec<Function>,
    index: HashMap<i64, usize>,
}

impl Functions {
    pub(crate) fn put(&mut self, f: Function) {
        match self.index.get(&f.id) {
            Some(&i) => self.list[i] = f,
            None => {
                self.index.insert(f.id, self.list.len());
                self.list.push(f);
            }
        }
    }

    pub fn get(&self, id: i64) -> Option<&Function> {
        self.index.get(&id).map(|&i| &self.list[i])
    }

    fn get_mut(&mut self, id: i64) -> Option<&mut Function> {
        self.index.get(&id).map(|&i| &mut self.list[i])
    }

    pub fn iter(&self) -> impl Iterator<Item = &Function> + Clone {
        self.list.iter()
    }

    fn iter_mut(&mut self) -> impl Iterator<Item = &mut Function> {
        self.list.iter_mut()
    }
}

/// Sets that grow together.
#[derive(Clone, Debug)]
pub struct Union<T> {
    index: HashMap<T, usize>,
    members: Vec<T>,
    up: Vec<usize>,
}

impl<T> Default for Union<T> {
    fn default() -> Self {
        Union { index: HashMap::new(), members: Vec::new(), up: Vec::new() }
    }
}

impl<T: Copy + Eq + Hash> Union<T> {
    pub fn find(&mut self, x: T) -> usize {
        let i = *self.index.entry(x).or_insert_with(|| {
            self.members.push(x);
            self.up.push(self.up.len());
            self.up.len() - 1
        });
        self.root(i)
    }

    /// The set of `x`; one of its own where it was never named.
    pub fn of(&self, x: T) -> Option<usize> {
        let mut i = *self.index.get(&x)?;
        while self.up[i] != i {
            i = self.up[i];
        }
        Some(i)
    }

    fn root(&mut self, mut i: usize) -> usize {
        while self.up[i] != i {
            self.up[i] = self.up[self.up[i]];
            i = self.up[i];
        }
        i
    }

    pub fn join(&mut self, a: T, b: T) {
        let (a, b) = (self.find(a), self.find(b));
        self.up[a] = b;
    }

    /// The sets in the order in which their first members were named.
    pub fn sets(&mut self) -> Vec<Vec<T>> {
        let mut place = HashMap::new();
        let mut out: Vec<Vec<T>> = Vec::new();
        for i in 0..self.members.len() {
            let root = self.root(i);
            let at = *place.entry(root).or_insert(out.len());
            if at == out.len() {
                out.push(Vec::new());
            }
            out[at].push(self.members[i]);
        }
        out
    }
}

/// A row of the database by the names of its columns.
#[derive(Clone, Copy)]
struct Row<'a> {
    columns: &'a [String],
    values: &'a [Value],
}

fn rows(t: &Table) -> impl Iterator<Item = Row<'_>> {
    t.rows.iter().map(|values| Row { columns: &t.columns, values })
}

/// Text of the database: not always UTF-8, then in the code page of western Windows.
pub fn decode(b: &[u8]) -> String {
    const HIGH: [char; 32] = [
        '€', '\u{fffd}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{fffd}', 'Ž', '\u{fffd}', '\u{fffd}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{fffd}',
        'ž', 'Ÿ',
    ];
    std::str::from_utf8(b).map(str::to_owned).unwrap_or_else(|_| b.iter().map(|&c| if (0x80..0xa0).contains(&c) { HIGH[usize::from(c - 0x80)] } else { char::from(c) }).collect())
}

impl Row<'_> {
    fn value(&self, name: &str) -> &Value {
        self.columns.iter().position(|c| c == name).map_or(&Value::Null, |i| &self.values[i])
    }

    fn text(&self, name: &str) -> String {
        match self.value(name) {
            Value::Null => String::new(),
            Value::Integer(i) => i.to_string(),
            Value::Real(f) => format!("{f:?}"),
            Value::Text(b) | Value::Blob(b) => decode(b),
        }
    }

    fn int(&self, name: &str) -> Option<i64> {
        match self.value(name) {
            Value::Integer(i) => Some(*i),
            Value::Real(f) => Some(*f as i64),
            Value::Text(b) => decode(b).trim().parse().ok(),
            _ => None,
        }
    }

    fn real(&self, name: &str) -> Option<f64> {
        match self.value(name) {
            Value::Integer(i) => Some(*i as f64),
            Value::Real(f) => Some(*f),
            Value::Text(b) => decode(b).trim().replace(',', ".").parse().ok(),
            _ => None,
        }
    }
}

/// A row of `Symbol`: a placed symbol.
struct Symbol {
    id: i64,
    center: i64,
    kind: i64,
    tag: String,
    own: String,
    page: i64,
    at: (Option<f64>, Option<f64>),
}

/// A row of `Center`: what one or several symbols show.
struct Center {
    id: i64,
    parent: i64,
    kind: i64,
    tag: String,
    part: String,
    position: i64,
}

/// Rows in the order of the database, by their number.
struct Keyed<T> {
    list: Vec<T>,
    index: HashMap<i64, usize>,
}

impl<T> Keyed<T> {
    fn new(list: Vec<T>, id: impl Fn(&T) -> i64) -> Self {
        Keyed { index: list.iter().enumerate().map(|(i, x)| (id(x), i)).collect(), list }
    }

    fn get(&self, id: i64) -> Option<&T> {
        self.index.get(&id).map(|&i| &self.list[i])
    }
}

/// Place of a connection point in the database, and whether it is on the internal side of a terminal.
type PinRow = (f64, f64, Option<bool>);

struct Reader<'a> {
    files: &'a Files,
    db: Database<'a>,
    symbols: Keyed<Symbol>,
    centers: Keyed<Center>,
    /// Values of an object by the number of the property.
    properties: HashMap<i64, HashMap<i64, String>>,
    pins: HashMap<i64, Vec<PinRow>>,
    /// Pages with their file, for what is read from them later.
    xml: HashMap<i64, Element>,
    core_of: HashMap<i64, (String, String, String)>,
    /// Jumper point of a terminal at an arrow: terminal, arrow.
    jumper_arrows: Vec<(i64, i64)>,
    /// Ends of the wiring of the panel at terminals: symbol, number.
    terminal_ends: Vec<(i64, String)>,
    p: Project,
}

const CARD: i64 = 15;
const CHANNEL: i64 = 16;
const TERMINAL: i64 = 4;
const SOCKET: i64 = 10;
const SHIELD: i64 = 11;
const PLUG: i64 = 12;
const ARROW: i64 = 14;
const CORE: i64 = 20;
const CABLE: i64 = 41;

// Numbers of properties (table `Types`).
const DESIGNATION: i64 = 97;
const MANUFACTURER: i64 = 63;
const TERMINAL_NUMBER: i64 = 315;
const LEVEL: i64 = 319;
const CORE_COLOR: i64 = 309;
const CORE_INDEX: i64 = 310;
const CORE_TEXT: i64 = 308;
const CABLE_LENGTH: i64 = 300;
const CABLE_COLOR_CODE: i64 = 301;
const WIRE_NAME: i64 = 130;
const CHANNEL_DIRECTION: i64 = 331;
const CHANNEL_COMMENT: i64 = 341;

/// Reads a page file without its project.
pub fn read_page(data: &[u8], name: &str) -> Result<Project, String> {
    pages::single(data, name)
}

/// Reads a project.
pub fn read(files: &Files) -> Result<Project, String> {
    let file = files.get("Database/WSCAD6.db").ok_or("no WSCAD project: Database/WSCAD6.db is missing")?;
    let db = Database::open(file, files.get("Database/WSCAD6.db-wal"))?;
    let mut r = Reader::new(files, db)?;
    r.pages()?;
    r.functions();
    r.duties();
    r.channel_comments()?;
    r.plugs();
    r.families();
    r.panel_terminals();
    r.terminals();
    r.cables()?;
    r.connections()?;
    r.references();
    r.jumpers();
    r.parts();
    r.panel();
    r.levels_from_wiring();
    r.product_groups();
    r.unnamed_pins();
    r.nets();
    r.check_jumpers();
    r.languages()?;
    r.settings();
    Ok(r.p)
}

impl<'a> Reader<'a> {
    fn new(files: &'a Files, db: Database<'a>) -> Result<Self, String> {
        let table = |name: &str| db.table(name).map(Option::unwrap_or_default);
        let id = |r: &Row, name: &str| r.int(name).unwrap_or(0);
        let symbols = rows(&table("Symbol")?).map(|r| Symbol {
            id: id(&r, "SymbolID"),
            center: id(&r, "ParentID"),
            kind: id(&r, "ItemType"),
            tag: tag(&r.text("BMK")),
            own: r.text("AspP"),
            page: id(&r, "PageID"),
            at: (r.real("x"), r.real("y")),
        }).collect();
        let centers = rows(&table("Center")?).map(|r| Center { id: id(&r, "ID"), parent: id(&r, "ParentID"), kind: id(&r, "ItemType"), tag: tag(&r.text("BMK")), part: r.text("ItemNumber").trim().to_owned(), position: id(&r, "Position") }).collect();
        let mut pins: HashMap<i64, Vec<PinRow>> = HashMap::new();
        for r in rows(&table("Pin")?) {
            let internal = r.int("Internal").filter(|i| matches!(i, 0 | 1)).map(|i| i == 1);
            pins.entry(id(&r, "SymbolID")).or_default().push((r.real("x").unwrap_or(0.0), r.real("y").unwrap_or(0.0), internal));
        }
        let mut properties: HashMap<i64, HashMap<i64, String>> = HashMap::new();
        for r in rows(&table("Data")?) {
            properties.entry(id(&r, "ID")).or_default().entry(id(&r, "Type")).or_insert_with(|| r.text("Data"));
        }
        // A text in several languages: the German one, else the first.
        let mut german = HashMap::new();
        for r in rows(&table("String")?) {
            let key = (id(&r, "ID"), id(&r, "Type"));
            let de = r.text("Language").eq_ignore_ascii_case("DE");
            if german.get(&key).is_none_or(|&g: &bool| de && !g) {
                properties.entry(key.0).or_default().insert(key.1, r.text("Text"));
                german.insert(key, de);
            }
        }
        let info = rows(&table("Param")?).map(|r| (format!("wscad.{}", r.text("Type")), r.text("Value"))).filter(|(_, v)| !v.is_empty()).collect();
        Ok(Reader {
            files,
            symbols: Keyed::new(symbols, |s: &Symbol| s.id),
            centers: Keyed::new(centers, |c: &Center| c.id),
            properties,
            pins,
            xml: HashMap::new(),
            core_of: HashMap::new(),
            jumper_arrows: Vec::new(),
            terminal_ends: Vec::new(),
            p: Project { info, ..Project::default() },
            db,
        })
    }

    fn table(&self, name: &str) -> Result<Table, String> {
        self.db.table(name).map(Option::unwrap_or_default)
    }

    fn property(&self, object: i64, number: i64) -> &str {
        self.properties.get(&object).and_then(|p| p.get(&number)).map_or("", String::as_str)
    }

    fn center_of(&self, symbol: i64) -> i64 {
        self.symbols.get(symbol).map_or(0, |s| s.center)
    }

    fn find(&mut self, what: &'static str, place: impl Into<String>) {
        self.p.findings.entry(what).or_default().push(place.into());
    }
}

/// A device tag; the program writes an empty function or location as `=+-K1`.
pub fn tag(t: &str) -> String {
    let t = t.trim();
    let t = t.strip_prefix('=').filter(|r| r.is_empty() || r.starts_with(['+', '-'])).unwrap_or(t);
    let mut out = String::new();
    let mut chars = t.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '+' || !matches!(chars.peek(), None | Some('-')) {
            out.push(c);
        }
    }
    out
}

/// White space to single blanks.
fn squeeze(t: &str) -> String {
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The colour of a code: `|` starts a colour, `&` a printed text, `/` separates two: `|GN|&-|YE` is `GN-YE`.
pub fn color(code: &str) -> String {
    let parts = code.split('/').map(|part| part.split('|').map(|t| t.strip_prefix('&').unwrap_or(t)).collect::<String>());
    parts.filter(|p| !p.is_empty()).collect::<Vec<_>>().join("/")
}

/// Short colours of the settings of the potentials, as the connections write them.
const SHORT_COLORS: [(&str, &str); 8] = [("sw", "BK"), ("bl", "BU"), ("or", "OG"), ("br", "BN"), ("gnge", "GNYE"), ("dbl", "DBl"), ("dblws", "DBl/WH"), ("vio", "VT")];

/// The number printed on a core, where its code names no colour.
fn print_of(code: &str) -> String {
    if let Some(t) = code.strip_prefix('#').filter(|_| !code.contains('|')) {
        return if SHORT_COLORS.iter().any(|(k, _)| t.eq_ignore_ascii_case(k)) { String::new() } else { t.trim().to_owned() };
    }
    if code.split(['/', '|']).any(|t| !t.is_empty() && !t.starts_with('&')) {
        return String::new();
    }
    color(code)
}

/// The name of a point in the source: its number, else its name.
fn pin_name(p: &Pin) -> String {
    Some(squeeze(&p.number)).filter(|n| !n.is_empty()).unwrap_or_else(|| squeeze(&p.name))
}

/// Unique names of the points of a symbol: as in the source, `A1#2` for the second; without one its number from 1,
/// with `?` where another point has it as its name. `unnamed` stay without.
pub fn pin_names(pins: &[Pin], unnamed: &BTreeSet<usize>) -> Vec<String> {
    let own: Vec<String> = pins.iter().map(pin_name).collect();
    let mut seen: HashMap<String, usize> = HashMap::new();
    own.iter().enumerate().map(|(i, name)| {
        let name = match name.as_str() {
            "" if unnamed.contains(&i) => return String::new(),
            "" => {
                let n = (i + 1).to_string();
                if own.contains(&n) { format!("?{n}") } else { n }
            }
            name => name.to_owned(),
        };
        let n = seen.entry(name.clone()).or_default();
        *n += 1;
        if *n == 1 { name } else { format!("{name}#{n}") }
    }).collect()
}

/// The name of a terminal in the net list and in jumpers.
pub fn terminal_key(f: &Function) -> String {
    f.level_in_name.map_or_else(|| f.terminal.clone(), |l| format!("{}@{l}", f.terminal))
}

/// A name to sort by: digits as numbers, before other text.
pub type Natural = Vec<(bool, u128, String)>;

pub fn natural(t: &str) -> Natural {
    let mut out: Natural = Vec::new();
    for c in t.chars() {
        match (c.to_digit(10), out.last_mut()) {
            (Some(d), Some((false, n, _))) => *n = n.saturating_mul(10).saturating_add(d.into()),
            (Some(d), _) => out.push((false, d.into(), String::new())),
            (None, Some((true, _, s))) => s.extend(c.to_lowercase()),
            (None, _) => out.push((true, 0, c.to_lowercase().collect())),
        }
    }
    out
}

fn digits(t: &str) -> Option<i64> {
    t.parse().ok().filter(|_| t.bytes().all(|c| c.is_ascii_digit()))
}

fn near(a: Point, b: Point) -> bool {
    (a.0 - b.0).abs() < 0.01 && (a.1 - b.1).abs() < 0.01
}

fn distinct<T: Eq + Hash>(items: impl IntoIterator<Item = T>) -> usize {
    items.into_iter().collect::<HashSet<_>>().len()
}

#[cfg(test)]
mod tests;
