//! The content of a project of another program, as its reader found it.
//!
//! Millimetres, the origin at the top left of the sheet, y downwards. The graphics and connection points of a
//! [`Definition`] are relative to its insertion point, already turned and mirrored: one definition for each
//! orientation. What the source does not say stays empty; nothing is derived from a cable type or a neighbour.
//!
//! A connection is given as drawn lines ([`Wire`]), joined by their geometry, or as a pair of connection points
//! without geometry ([`Connection`]); a reader may use both.

use openecraft_core::symbols::{Anchor, ContactKind, FieldKind, PinKind, PlcChannelDef, PlcPoint, PortKind};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

pub type Point = (f64, f64);
pub type Rgb = [u8; 3];
/// A connection point: the placement and the index of the point in its definition.
pub type Node = (String, usize);
/// Values of the source by their name there. A name with a dot is a property of the project (`plc.address`).
pub type Values = BTreeMap<String, Value>;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pin {
    pub name: String,
    pub at: Point,
    pub port: Option<PortKind>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Function {
    #[default]
    Main,
    Coil,
    Auxiliary,
    Contact(ContactKind),
    Terminal,
    Plug(PinKind),
    Junction,
    Potential,
    Interruption,
    Graphic,
    Connection,
    BlackBox,
    Plc,
}

/// A text stands with the baseline of its first line on `at`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Graphic {
    Path { points: Vec<Point>, closed: bool, filled: bool, dashed: bool, width: f64, color: Option<Rgb> },
    Circle { center: Point, radius: f64, filled: bool, color: Option<Rgb> },
    Text { at: Point, text: String, size: f64, angle: f64, anchor: Option<Anchor>, color: Option<Rgb> },
    Field { kind: FieldKind, at: Point, size: f64, angle: f64, anchor: Option<Anchor> },
    /// `data` is base64, the corners from the top left clockwise.
    Image { name: String, data: String, corners: [Point; 4] },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Domain {
    #[default]
    Electrical,
    Fluid,
    Process,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Definition {
    pub key: String,
    pub name: String,
    pub domain: Domain,
    pub function: Function,
    pub graphics: Vec<Graphic>,
    pub pins: Vec<Pin>,
    /// Pairs of pins joined inside the symbol.
    pub bridges: Vec<(usize, usize)>,
    pub letter: String,
    /// A simplified graphic stands for one that could not be read.
    pub replacement: bool,
    pub source: Values,
    /// `Some(false)`: the graphic already shows the device tag.
    pub show_tag: Option<bool>,
    /// The graphic already shows the label.
    pub shows_label: bool,
    pub plc_point: Option<PlcPoint>,
    pub plc_channels: Vec<PlcChannelDef>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Placement {
    pub id: String,
    pub definition: String,
    pub at: Point,
    /// The whole device tag, such as `=A1+S1-K1`.
    pub tag: String,
    /// The number of a terminal or the name of an interruption.
    pub label: String,
    pub pin_names: Vec<String>,
    /// Indexes of `pin_names` the source leaves empty: named in the definition only.
    pub replaced_pin_names: Vec<usize>,
    /// `pin_names` are those of a terminal too.
    pub terminal_pin_names: bool,
    pub function_text: String,
    /// Whether the source calls it the main function.
    pub main: Option<bool>,
    /// Part numbers with their quantity as the source writes it.
    pub parts: Vec<(String, Value)>,
    /// The function of the source it shows; empty: one of its own.
    pub function: String,
    pub source: Values,
    pub values: Values,
    /// May be moved where its points would lie on those of another net.
    pub movable: bool,
    /// It is another representation of this placement.
    pub shows: String,
    /// Not the main function of its device, although its symbol is one.
    pub auxiliary: bool,
    /// Texts moved by hand: `tag`, `mirror` (the contact image), `label` or `xref`, with the offset, the anchor and the angle.
    /// That of the label is on its baseline, the others are as the project has them.
    pub text_places: BTreeMap<String, (f64, f64, Option<Anchor>, f64)>,
    pub level: Option<u8>,
    /// The level and the base terminal of a terminal with a number of its own on an upper level.
    pub block: Option<(u8, String)>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Wire {
    pub id: String,
    pub points: Vec<Point>,
    pub color: String,
    pub cross_section: String,
    pub medium: Option<String>,
    pub cable: String,
    pub core: String,
    /// The connection of the source it draws.
    pub connection: String,
    pub wire_type: String,
    pub number: String,
    pub source: Values,
}

/// A connection without a drawing. An end may name a placement that is on no page: it counts for the net only.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Connection {
    pub id: String,
    pub a: Node,
    pub b: Node,
    pub page: String,
    pub color: String,
    pub cross_section: String,
    pub cable: String,
    pub core: String,
    pub core_id: String,
    pub potential: String,
    pub potential_kind: String,
    pub designation: String,
    /// `false`: the net only, such as an automatic jumper.
    pub draw: bool,
    pub wire_type: String,
    pub number: String,
    /// The wires of the pages draw it already.
    pub drawn: bool,
    pub source: Values,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Text {
    /// On the baseline of the first line.
    pub at: Point,
    pub text: String,
    pub size: f64,
    pub angle: f64,
    pub anchor: Option<Anchor>,
    /// `Top`, `Middle`, `Bottom` or empty.
    pub vertical: String,
    pub color: Option<Rgb>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub width_factor: f64,
    pub link: String,
    pub layer: String,
}

impl Default for Text {
    fn default() -> Text {
        Text { at: (0.0, 0.0), text: String::new(), size: 2.5, angle: 0.0, anchor: None, vertical: String::new(), color: None, bold: false, italic: false, underline: false, width_factor: 1.0, link: String::new(), layer: String::new() }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shape {
    /// The kind as the project names it: `Line`, `Rect`, `Ellipse`, `Polyline`, `Polygon`, `Circle` (centre and a
    /// point on it) or `Arc` (centre and start).
    pub kind: String,
    pub points: Vec<Point>,
    pub filled: bool,
    pub dashed: bool,
    pub width: f64,
    pub color: Option<Rgb>,
    /// Degrees of an arc, counterclockwise.
    pub sweep: f64,
    pub least_width: f64,
}

impl Default for Shape {
    fn default() -> Shape {
        Shape { kind: String::new(), points: Vec::new(), filled: false, dashed: false, width: 0.25, color: None, sweep: 0.0, least_width: 0.1 }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Image {
    pub a: Point,
    pub b: Point,
    pub name: String,
    /// base64
    pub data: String,
}

/// A part in an enclosure, from its upper left corner on the mounting surface.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mounted {
    pub kind: String,
    pub at: Point,
    pub width: f64,
    pub height: f64,
    pub depth: f64,
    pub z: f64,
    /// Degrees clockwise, a multiple of 90.
    pub rotation: u16,
    pub tag: String,
    pub face: String,
    pub terminal: String,
    pub part: String,
    pub round: bool,
    pub source: Values,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RoutingPath {
    pub name: String,
    pub points: Vec<[f64; 3]>,
    pub width: f64,
    pub kind: String,
    /// Percent kept free.
    pub reserve: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Enclosure {
    pub name: String,
    /// 0: from its parts.
    pub width: f64,
    pub height: f64,
    pub depth: f64,
    pub part: String,
    pub tag: String,
    pub kind: String,
    pub plate_origin: Option<[f64; 3]>,
    pub plate_size: Option<Point>,
    pub parts: Vec<Mounted>,
    pub paths: Vec<RoutingPath>,
    pub source: Values,
}

/// The drawing area of a frame with the names of its columns and rows.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Grid {
    pub a: Point,
    pub b: Point,
    pub columns: Vec<String>,
    pub rows: Vec<String>,
}

/// The drawn frame of a sheet. Its texts may hold placeholders (`{page.name}`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Frame {
    pub name: String,
    pub width: f64,
    pub height: f64,
    pub shapes: Vec<Shape>,
    pub texts: Vec<Text>,
    pub images: Vec<Image>,
    /// Left edge, widths and first number of the columns.
    pub columns: Option<(f64, Vec<f64>, u32)>,
    pub grid: Option<Grid>,
    /// Fields of the frame by their name in the project, in place of those from `grid` and `columns`.
    pub fields: Values,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Page {
    pub name: String,
    pub title: String,
    /// As the project names it: `Schematic`, `Graphic`, `{"Report": "device_list"}`.
    pub kind: Value,
    pub function: String,
    pub location: String,
    pub document: String,
    pub placements: Vec<Placement>,
    pub wires: Vec<Wire>,
    pub junctions: Vec<Point>,
    /// The source draws its junctions as points.
    pub junction_points: bool,
    pub texts: Vec<Text>,
    pub shapes: Vec<Shape>,
    pub images: Vec<Image>,
    pub title_block: BTreeMap<String, String>,
    pub source: Values,
    pub drawn_frame: String,
    pub frame: String,
    /// The title block, where it is not the default one of the project.
    pub form: String,
    /// The report block whose result it shows.
    pub report: String,
}

impl Page {
    pub fn full_name(&self) -> String {
        let part = |sign: char, s: &str| if s.is_empty() { String::new() } else { format!("{sign}{s}") };
        let structure = part('=', &self.function) + &part('+', &self.location) + &part('&', &self.document);
        if structure.is_empty() { self.name.clone() } else { format!("{structure}/{}", self.name) }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Core {
    pub id: String,
    /// Unique in its cable (`BK`, `BK#2`).
    pub name: String,
    pub color: String,
    pub cross_section: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Cable {
    pub kind: String,
    pub cross_section: String,
    /// Metres.
    pub length: f64,
    pub part: String,
    pub description: String,
    pub cores: Vec<Core>,
    pub source: Values,
    pub values: Values,
    pub shielded: Option<bool>,
    /// `both`, `first`, `second` or `none`.
    pub shield_ends: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Strip {
    pub terminals: Vec<String>,
    pub jumpers: Vec<Vec<String>>,
    /// Kind of a jumper by its index, where it is no plug-in one.
    pub jumper_kinds: BTreeMap<usize, String>,
    /// Names the source gives to several terminals while its jumpers know them by name only.
    pub ambiguous_names: Vec<String>,
    pub pe_rail: bool,
    pub spares: u32,
    pub levels: BTreeMap<String, u8>,
    /// The placements each jumper joins, where names do not say it.
    pub jumper_members: Vec<(Vec<String>, Vec<String>)>,
    /// Joined terminals of one name.
    pub jumper_symbols: Vec<Vec<String>>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Device {
    pub description: String,
    pub values: Values,
    pub parts: Vec<(String, Value)>,
    /// Numbers of `parts` whose quantity is that of the whole device.
    pub totals: Vec<String>,
}

/// An identifier of the structure of the plant.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Structure {
    /// `Function`, `Location`, `Assignment`, `Installation`, `Other` or `Product`.
    pub aspect: String,
    /// The whole text without its sign.
    pub identifier: String,
    pub description: String,
    pub defined: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LossKind {
    #[default]
    Missing,
    GraphicOnly,
    Ambiguous,
    Different,
    Note,
}

/// Something of the source the project does not hold as it was.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Loss {
    pub kind: LossKind,
    pub text: String,
    pub count: usize,
    pub place: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum LineEnd {
    Node(Node),
    At(Point),
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Source {
    pub name: String,
    pub format: String,
    pub info: BTreeMap<String, String>,
    pub definitions: BTreeMap<String, Definition>,
    pub pages: Vec<Page>,
    pub connections: Vec<Connection>,
    /// Connections of the source its reader could not read.
    pub unread_connections: Vec<String>,
    /// Lines that are a drawing only: the full name of the page and both ends.
    pub drawn_lines: Vec<(String, LineEnd, LineEnd)>,
    pub devices: BTreeMap<String, Device>,
    pub structures: Vec<Structure>,
    pub frames: BTreeMap<String, Frame>,
    pub default_frame: String,
    pub forms: Value,
    pub report_blocks: Vec<Value>,
    /// Parts by their number, as the project holds them.
    pub parts: BTreeMap<String, Value>,
    /// Parts of the bill of materials at no device: number, quantity, where the source has it.
    pub loose_parts: Vec<(String, Value, String)>,
    /// Each function of the source with a part is one piece of it; else a device has a part once.
    pub parts_by_function: bool,
    pub strips: BTreeMap<String, Strip>,
    pub cables: BTreeMap<String, Cable>,
    /// Points that are one net without a connection of the source.
    pub same_net: Vec<Vec<Node>>,
    pub net_names: Vec<(Node, String)>,
    pub enclosures: Vec<Enclosure>,
    pub losses: Vec<Loss>,
    /// Potentials, PLC cards by device, PLC stations, cross reference and fluid settings, as the project holds them.
    pub potentials: Vec<Value>,
    pub plc_cards: BTreeMap<String, Value>,
    pub stations: Vec<Value>,
    pub xref: Value,
    pub fluid: Value,
    /// Languages and dictionary, as the project holds them.
    pub languages: Value,
    /// PLC program for the simulation.
    pub program: String,
    /// What the project has no field for, by its name: kept with the project.
    pub raw: BTreeMap<String, Value>,
    /// The connections the source draws say which way its tee junctions lead.
    pub tees_from_connections: bool,
    /// Leave out a tee that fits none of these connections.
    pub confirmed_tees_only: bool,
    pub large_junction_points: bool,
    /// Each drawn wire is a connection of the source.
    pub drawn_targets: bool,
    /// The same for the nets only whose wires lead from connection point to connection point.
    pub drawn_targets_by_net: bool,
}
