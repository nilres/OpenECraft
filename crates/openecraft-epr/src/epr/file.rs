//! What an `.epr` file holds, as its records describe it (`docs/epr-format.md`).
//! Lengths are tenths of a millimetre, as in the file.

use super::chunk::Chunk;
use std::collections::HashMap;

pub(super) type Pt = (i32, i32);

/// Types of the drawing records.
pub(super) mod kind {
    pub const LINE: u8 = 1;
    pub const CURVE: u8 = 2;
    pub const QUAD: u8 = 3;
    pub const TRIANGLE: u8 = 4;
    pub const ELLIPSE: u8 = 5;
    pub const SYMBOL_TEXT: u8 = 6;
    pub const PIN: u8 = 7;
    pub const TEXT: u8 = 11;
    pub const PICTURE: u8 = 12;
    pub const TABLE: u8 = 13;
}

/// A drawing record of a symbol or a sheet.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Record {
    pub pts: [Pt; 4],
    pub kind: u8,
    pub filled: bool,
    pub pen: i32,
    /// Symbols: the variant the record belongs to and how (0 only, 1 from, 2 up to).
    pub variant: u16,
    pub mode: u16,
    /// Symbols: moved by this for every variant after the first.
    pub shift: Pt,
    /// Symbols: the option bits it depends on and the states it asks for.
    pub mask: u32,
    pub states: u32,
    /// Texts: font size in pt (sheets), angle, alignment (0 left, 1 centred, 2 right).
    pub size: i32,
    pub angle: i32,
    pub align: u8,
    pub frame: bool,
    pub wrap: bool,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub color: [u8; 3],
    /// Symbol texts: number of the text and how it turns with the symbol (0 never,
    /// 1 upright, 2 with the symbol). Connection points: their number and the number
    /// of the text with their name.
    pub text: i32,
    pub turn: u8,
    pub pin: i32,
    /// Pictures: number of the picture. Tables: columns and rows.
    pub columns: i32,
    pub rows: i32,
}

impl Record {
    fn read(c: &Chunk, at: usize) -> Record {
        let kind = c.u8(at + 60);
        let sheet_text = kind == kind::TEXT;
        Record {
            pts: [c.point(at), c.point(at + 8), c.point(at + 16), c.point(at + 24)],
            kind,
            filled: c.flag(at + 40),
            pen: c.i32(at + 64),
            variant: c.u16(at + 68),
            mode: c.u16(at + 70),
            shift: c.point(at + 52),
            mask: !c.u32(at + 76),
            states: c.u32(at + 72),
            size: c.i32(at + 16),
            angle: c.i32(at + 20),
            align: if sheet_text { c.u8(at + 24) } else { c.u8(at + 16) },
            frame: c.flag(at + 25),
            wrap: c.flag(at + 26),
            bold: c.flag(at + 27),
            italic: c.flag(at + 28),
            underline: c.flag(at + 29),
            color: [c.u8(at + 32), c.u8(at + 33), c.u8(at + 34)],
            text: if kind == kind::PIN { c.i32(at + 20) } else { c.i32(at + 28) },
            turn: c.u8(at + 32),
            pin: c.i32(at + 16),
            columns: c.i32(at + 16),
            rows: c.i32(at + 20),
        }
    }

    /// Whether the record is drawn for a placed symbol.
    pub fn shown(&self, variant: i32, options: u32) -> bool {
        let own = self.variant as i32;
        let fits = match self.mode {
            0 => own == variant,
            1 => own <= variant,
            _ => own >= variant,
        };
        fits && options & self.mask == self.states & self.mask
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Symbol {
    pub id: u64,
    pub name: String,
    /// Template of the tag, e.g. `-F%C`.
    pub template: String,
    pub records: Vec<Record>,
    /// The texts of the drawing, numbered from 1.
    pub texts: Vec<String>,
    pub variants: Vec<String>,
    /// Bit and name of the options.
    pub options: Vec<(u32, String)>,
    /// Alternative texts: number of the text, number of the set, the text.
    pub alternatives: Vec<(i32, i32, String)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Placed {
    pub id: u64,
    pub symbol: u64,
    pub pos: Pt,
    pub tag_at: Pt,
    pub tag_align: u8,
    pub value_at: Pt,
    pub value_align: u8,
    /// Quarter turns clockwise, then mirrored left to right / top to bottom.
    pub turns: u8,
    pub mirror_x: bool,
    pub mirror_y: bool,
    pub scale: f32,
    pub variant: i32,
    pub options: u32,
    pub alternative: i32,
    /// The number `%C` stands for in the tag, when it has one.
    pub counter: Option<u8>,
    pub tag: String,
    /// Id of the symbol whose device this one belongs to: the coil of a contact.
    pub main: u64,
    /// Location of the sheet of that symbol, where it differs from the one of this sheet.
    pub main_location: Option<String>,
    /// Texts of its own instead of those of the drawing: number and text.
    pub texts: Vec<(i32, String)>,
    pub value: String,
    pub function: String,
    pub part: u64,
}

/// What a wire end is connected to.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct End {
    /// 0 nothing, 1 symbol, 2 busbar, 3 wire, 5 terminal, 6 reference.
    pub kind: u8,
    pub id: u64,
    pub pin: i32,
}

pub(super) mod end {
    pub const SYMBOL: u8 = 1;
    pub const BUSBAR: u8 = 2;
    pub const WIRE: u8 = 3;
    pub const TERMINAL: u8 = 5;
    pub const REFERENCE: u8 = 6;
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Wire {
    pub ends: [End; 2],
    pub wire_type: i32,
    pub jumper: bool,
    pub points: Vec<Pt>,
    pub label: String,
}

pub(super) mod object {
    pub const TERMINAL: u8 = 0;
    pub const BUSBAR: u8 = 1;
    pub const REFERENCE: u8 = 2;
    pub const CONTACT_MIRROR: u8 = 5;
}

/// A terminal, busbar, reference or contact mirror on a sheet.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Object {
    pub id: u64,
    pub kind: u8,
    pub pos: Pt,
    pub text: String,
    /// Terminals: number of the strip and of the terminal.
    pub strip: i32,
    pub number: i32,
    /// Busbars: id of the busbar of the plant and the length.
    pub bar: u64,
    pub length: i32,
    /// References: the plant they point to and the direction of the arrow in tenths
    /// of a degree.
    pub target: u64,
    /// References: the sheet of that plant they point to.
    pub target_sheet: u64,
    /// References: the reference that continues the wire there, 0 when the file names none.
    pub partner: u64,
    pub direction: i32,
}

/// A drawing object of a sheet with its text or the cells of its table.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Drawing {
    pub record: Record,
    pub text: String,
    pub cells: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Sheet {
    /// Unique inside its plant.
    pub id: u64,
    pub name: String,
    pub location: String,
    /// 0 cover, 1 contents, 2 cross references, 3 schematic, 4 terminal diagram,
    /// 5 fuse overview, 6 parts list.
    pub kind: u8,
    pub number: u16,
    pub sub: u8,
    pub portrait: bool,
    /// Number of current paths, 0: as the plant.
    pub paths: i32,
    pub wires: Vec<Wire>,
    pub placed: Vec<Placed>,
    pub objects: Vec<Object>,
    pub drawings: Vec<Drawing>,
}

pub(super) mod sheet {
    pub const COVER: u8 = 0;
    pub const CONTENTS: u8 = 1;
    pub const CROSS_REFERENCES: u8 = 2;
    pub const FUSES: u8 = 5;
    pub const SCHEMATIC: u8 = 3;
    pub const TERMINALS: u8 = 4;
    pub const PARTS: u8 = 6;
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Plant {
    pub id: u64,
    pub name: String,
    pub short: String,
    pub creator: String,
    pub number: String,
    /// Width and height of the paper, upright.
    pub paper: Pt,
    /// The title block of the plant, when it has one of its own.
    pub title: Option<TitleBlock>,
    pub paths: i32,
    pub zero_based: bool,
    /// Number and tag of the terminal strips.
    pub strips: Vec<(i32, String)>,
    /// Id, name and number of the potential of the busbars.
    pub bars: Vec<(u64, String, i32)>,
    pub sheets: Vec<Sheet>,
}

/// A title block: its drawing with coordinates from 0 to 10 000 across the block.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct TitleBlock {
    /// In tenths of a millimetre.
    pub height: i32,
    pub records: Vec<Record>,
    /// The texts of the drawing, numbered from 1.
    pub texts: Vec<String>,
}

fn title_block(c: &Chunk) -> TitleBlock {
    TitleBlock {
        height: c.i32(0),
        records: c.child("GRS").map(|g| (0..g.data.len() / 80).map(|i| Record::read(g, i * 80)).collect()).unwrap_or_default(),
        texts: c.child("STR").map(Chunk::strings).unwrap_or_default(),
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct WireType {
    pub number: i32,
    pub name: String,
    /// In hundredths of a square millimetre.
    pub cross_section: i32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Pen {
    pub number: i32,
    /// In tenths of a millimetre.
    pub width: i32,
    pub color: [u8; 3],
    /// 0 solid, 1 dashed, 2 dash-dot, 3 dotted.
    pub style: i32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct PartRecord {
    pub id: u64,
    pub name: String,
    pub type_number: String,
    pub article: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Picture {
    pub number: i32,
    pub name: String,
    pub jpeg: Vec<u8>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct File {
    pub name: String,
    /// Days since 1899-12-30.
    pub created: f64,
    pub changed: f64,
    pub title: Option<TitleBlock>,
    pub owner: String,
    pub customer: String,
    pub wire_types: Vec<WireType>,
    pub pens: Vec<Pen>,
    pub parts: Vec<PartRecord>,
    pub symbols: Vec<Symbol>,
    pub plants: Vec<Plant>,
    pub pictures: Vec<Picture>,
}

fn child_text(c: &Chunk, tag: &str) -> String {
    c.child(tag).map(Chunk::string).unwrap_or_default()
}

fn symbol(c: &Chunk) -> Symbol {
    let mut s = Symbol { id: c.id(80), name: c.text(0, 40), template: c.text(40, 24), ..Default::default() };
    let Some(g) = c.child("GRD") else { return s };
    for part in &g.children {
        match &part.tag {
            b"GRS" => s.records = (0..part.data.len() / 80).map(|i| Record::read(part, i * 80)).collect(),
            b"STR" => s.texts = part.strings(),
            b"SEI" => s.variants = part.strings(),
            b"OPT" => s.options.push((part.u32(4), child_text(part, "STR"))),
            b"ALT" => s.alternatives.push((part.i32(0), part.i32(4), child_text(part, "STR"))),
            _ => {}
        }
    }
    s
}

/// Days since 1899-12-30 an object can have been created on: 1982 to 2118.
const TIMES: std::ops::Range<f64> = 30_000.0..80_000.0;

fn placed(c: &Chunk) -> Placed {
    let turn = c.u8(72);
    Placed {
        id: c.id(96),
        symbol: c.id(104),
        pos: c.point(64),
        tag_at: c.point(40),
        tag_align: c.u8(50),
        value_at: c.point(52),
        value_align: c.u8(62),
        turns: match turn & 7 {
            1 => 1,
            2 => 2,
            0 => 0,
            _ => 3,
        },
        mirror_x: turn & 0x10 != 0,
        mirror_y: turn & 0x08 != 0,
        scale: c.f32(76),
        variant: c.i32(88),
        options: c.u32(92),
        alternative: c.i32(84),
        counter: Some(c.u8(152)).filter(|n| *n != u8::MAX),
        main: c.child("OWR").map_or(0, |o| o.id(0)),
        main_location: None,
        texts: c.all("ALT").map(|a| (a.i32(0), child_text(a, "STR"))).collect(),
        tag: child_text(c, "TIT"),
        value: child_text(c, "WRT"),
        function: child_text(c, "FKT"),
        // Version 6.1 has the part in the record itself; an id is a time, anything else is left over there.
        part: c.child("IDL").map_or_else(|| if TIMES.contains(&c.f64(112)) { c.id(112) } else { 0 }, |p| p.id(0)),
    }
}

fn wire(c: &Chunk) -> Wire {
    // The record of the first end has four bytes more in front of the id.
    let end = |kind: usize, id: usize, pin: usize| End { kind: c.u8(kind), id: c.id(id), pin: c.i32(pin) };
    Wire {
        ends: [end(0, 8, 16), end(20, 24, 32)],
        wire_type: c.i32(52),
        jumper: c.flag(57),
        points: c.all("VBP").map(|p| p.point(0)).collect(),
        label: c.child("BZD").map(|b| child_text(b, "STR")).unwrap_or_default(),
    }
}

fn object(c: &Chunk) -> Object {
    let kind = c.u8(20);
    let mut o = Object { id: c.id(0), kind, pos: c.point(24), text: child_text(c, "TIT"), ..Default::default() };
    match kind {
        object::TERMINAL => (o.strip, o.number) = (c.i32(32), c.i32(36)),
        object::BUSBAR => (o.bar, o.length) = (c.id(32), c.i32(40)),
        object::REFERENCE => (o.target, o.target_sheet, o.partner, o.direction) = (c.id(32), c.id(40), c.id(48), c.i32(56)),
        _ => {}
    }
    o
}

fn sheet(c: &Chunk) -> Sheet {
    let mut s = Sheet {
        id: c.id(72),
        name: c.text(0, 51),
        location: c.text(51, 21),
        kind: c.u8(88),
        number: c.u16(93),
        sub: c.u8(92),
        portrait: c.i32(96) > 2000,
        paths: c.i32(100).max(0),
        ..Default::default()
    };
    for part in &c.children {
        match &part.tag {
            b"VBG" => s.wires.push(wire(part)),
            b"VSY" => s.placed.push(placed(part)),
            b"OBJ" => s.objects.push(object(part)),
            b"ZCN" => {
                let record = Record::read(part, 0);
                // The text of a sheet without a font size, as version 6.1 writes all of them, is in a chunk of its own.
                let text = child_text(part, if record.kind == kind::SYMBOL_TEXT { "STR" } else { "STL" });
                s.drawings.push(Drawing { record, text, cells: part.child("STR").map(Chunk::strings).unwrap_or_default() });
            }
            _ => {}
        }
    }
    s
}

/// Number and tag of a terminal strip.
fn strip(c: &Chunk) -> (i32, String) {
    // Version 6.1 has the tag in the record.
    let (number, tag) = if c.data.len() >= 88 { (c.i32(64), c.text(40, 24)) } else { (c.i32(52), String::new()) };
    let named = [child_text(c, "TIT"), tag, c.text(0, 40)];
    (number, named.into_iter().find(|t| !t.trim().is_empty()).unwrap_or_default())
}

/// The tag a template stands for: `%S` the number of the sheet, `%C` the counter, `%A` the plant, `%P` the location. `%R`
/// is a place in a rack: without one it takes the character behind it along; `%B` keeps the one behind it only after
/// other text.
pub(super) fn fill_tag(template: &str, counter: Option<u8>, sh: &Sheet, plant: &str) -> String {
    let mut out = String::new();
    let mut chars = template.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('S') if sh.number > 0 => out.push_str(&sheet_number(sh)),
            Some('C') => out.push_str(&counter.map(|n| n.to_string()).unwrap_or_default()),
            Some('A') => out.push_str(plant),
            Some('P') => out.push_str(sh.location.trim().trim_start_matches('+')),
            Some('R') => drop(chars.next_if(|c| *c != '%')),
            Some('B') if out.is_empty() => drop(chars.next()),
            // The owner of a symbol is empty; other placeholders are not known.
            _ => {}
        }
    }
    out
}

pub(super) fn sheet_number(sh: &Sheet) -> String {
    if sh.sub > 0 { format!("{}.{}", sh.number, sh.sub) } else { sh.number.to_string() }
}

/// Fills in the tags of the symbols: a contact has the one of its main symbol, wherever that is drawn.
fn fill_tags(plant: &mut Plant) {
    let short = if plant.short.trim().is_empty() { plant.name.trim() } else { plant.short.trim() }.to_string();
    for sh in &mut plant.sheets {
        let mut placed = std::mem::take(&mut sh.placed);
        for pl in &mut placed {
            pl.tag = fill_tag(&pl.tag, pl.counter, sh, &short);
        }
        sh.placed = placed;
    }
    let mains: HashMap<u64, (String, String)> = plant.sheets.iter().flat_map(|sh| sh.placed.iter().map(|pl| (pl.id, (pl.tag.clone(), sh.location.clone())))).collect();
    for sh in &mut plant.sheets {
        for pl in &mut sh.placed {
            if let Some((tag, location)) = mains.get(&pl.main).filter(|m| !m.0.trim().is_empty()) {
                pl.tag.clone_from(tag);
                pl.main_location = Some(location.clone()).filter(|l| *l != sh.location);
            }
        }
    }
}

fn plant(c: &Chunk) -> Plant {
    let mut plant = Plant {
        id: c.id(136),
        name: c.text(0, 55),
        short: c.text(55, 11),
        creator: c.text(66, 50),
        number: c.text(116, 20),
        paper: c.point(152),
        title: c.child("FUS").map(title_block),
        paths: c.i32(176),
        zero_based: c.flag(196),
        strips: c.all("KLM").map(strip).collect(),
        bars: c.all("SMS").map(|b| (b.id(32), child_text(b, "TIT"), b.i32(44))).collect(),
        sheets: c.all("BLT").map(sheet).collect(),
    };
    fill_tags(&mut plant);
    plant
}

impl File {
    pub fn read(prj: &Chunk) -> File {
        let rgb = |c: &Chunk, at: usize| [c.u8(at), c.u8(at + 1), c.u8(at + 2)];
        File {
            name: prj.text(0, 100),
            created: prj.f64(120),
            changed: prj.f64(136),
            title: prj.child("FUS").map(title_block),
            owner: child_text(prj, "TIT"),
            customer: child_text(prj, "WRT"),
            wire_types: prj.all("LTG").map(|c| WireType { number: c.i32(36), name: c.text(0, 20), cross_section: c.i32(20) }).collect(),
            pens: prj.all("SIT").map(|c| Pen { number: c.i32(32), width: c.i32(20), color: rgb(c, 24), style: c.i32(28) }).collect(),
            parts: prj.all("BTL").map(|c| PartRecord { id: c.id(0), name: c.text(44, 40), type_number: c.text(84, 40), article: c.text(124, 40) }).collect(),
            symbols: prj.all("SYM").map(symbol).collect(),
            plants: prj.all("ANL").map(plant).collect(),
            pictures: prj
                .all("BLD")
                .map(|c| Picture { number: c.i32(20), name: c.text(0, 20), jpeg: c.child("JPG").map(|j| j.data.clone()).unwrap_or_default() })
                .collect(),
        }
    }
}
