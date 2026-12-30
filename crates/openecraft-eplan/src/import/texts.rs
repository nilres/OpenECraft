//! Texts of functions and definition points: each shows a property of its object at a place of its own.

use super::symbols::{self, extent};
use super::{Import, LAYOUT, TAG, TEXTS};
use crate::eod::{Prop, Value};
use crate::graphics::{Form, Placeholder, Text};
use crate::plc::Target;
use crate::project::{Fields, Function, Props};
use openecraft_core::symbols::FieldKind;
use openecraft_import::model::{self, Graphic, LossKind};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Class of a text that shows a property, and the property it is stored in.
const CLASS: u16 = 53;
const SHOWN: u16 = 0xEA65;
/// Of such a text: its number, marks, the one it is below, what its place refers to, and which of two it is.
const NUMBER: u16 = 0xEA64;
const MARKS: u16 = 0xEBF4;
const LAYER: u16 = 0xEBFB;
const BELOW: u16 = 0xEC56;
const REFERS: u16 = 0xEC57;
const WHICH: u16 = 0xEE19;
/// Point of the box of a device a text is placed from; without it from where the device is placed.
const REFERENCE: u16 = 0xEE1A;
/// Which coordinates of a text are those of the page and not measured from the object: 1 across, 2 up, 3 both.
const ON_PAGE: u16 = 0xEE1B;
/// Format of a text and its height there.
const FORMAT: u16 = 0xEC59;
const HEIGHT: u16 = 0xEE21;
/// Value of `REFERENCE`: the connection point the text is about.
const CONNECTION_POINT: i64 = 16;
/// Bit of `REFERS` of the first one of a column: the others stand above it.
const UPWARDS: i64 = 16;
/// Value of `REFERS`: a text the source does not show.
const NOT_SHOWN: i64 = 64;
/// Bit of `MARKS`: the source does not show the value of the main function there.
const OWN_ONLY: i64 = 0x40;
/// Descriptions of connection points.
const PIN_TEXTS: u16 = 0xEB1A;
/// Layer of the text of a path.
const PATH_TEXTS: i64 = 110;
/// Width of a path without a frame that says it.
const PATH: f64 = 42.0;

/// Properties of functions.
const TAG_SHOWN: i64 = 20010;
const PART: u16 = 20100;
const ADDRESS: i64 = 20400;
const SYMBOLIC: [i64; 2] = [20402, 20404];
const BLOCK: i64 = 20201;
const BLOCK_FORMAT: u16 = 20202;
const PIN_NAME: i64 = 20028;
const PATH_TEXT: i64 = 20031;
const ADDITIONAL: i64 = 20901;
const PLUG: u16 = 20406;
const CABLE: [u16; 3] = [20042, 20043, 20068];
const SECTION: i64 = 31007;
const SECTION_AND_UNIT: [u16; 2] = [31002, 31059];
const PART_NUMBER: u16 = 22001;
const PICTURE: i64 = 22045;
/// The program itself shows these: tag, terminal, cross references and address.
const BY_PROGRAM: [i64; 8] = [20010, 20011, 20030, 20300, 20301, 20302, 20306, 20400];
/// The cross reference to the main function of the device. The program shows it, so it never has a value here.
const TO_MAIN: i64 = 20300;
/// These have a line also without a value: the tag of a cable, and what the program shows or this import does not know.
const ALWAYS_A_LINE: [i64; 5] = [20005, 20183, 20215, 20301, 20919];
/// The source does not show them though they have a value.
const NEVER: [i64; 2] = [20308, 31002];
/// The program for the symbolic address: its signs where the project does not say others.
const SIGNS: [(&str, &str); 6] = [("PlantDesignationMain", "="), ("PlantDesignationSub", "."), ("MountingLocationMain", "+"), ("MountingLocationSub", "."), ("DeviceTag", "-"), ("ConnectionDesignation", ":")];

/// A value, empty if there is none; or why it is not taken over.
type Shows = Result<String, &'static str>;

/// The unit of a cross-section by its number.
fn unit(number: &str, known: &[&str]) -> Option<&'static str> {
    known.contains(&number.trim()).then_some("mm²")
}

fn section(fields: &Fields) -> Shows {
    let [size, u] = SECTION_AND_UNIT.map(|id| fields.text(id).trim());
    match unit(u, &["1"]) {
        _ if size.is_empty() => Ok(String::new()),
        Some(unit) => Ok(format!("{size} {unit}")),
        None => Err("text with a cross-section in a unit that is not known"),
    }
}

/// The value of a format like `[20201<20404,…][SP]`; `None` with a part of it that is not known.
fn block(format: &str, value: impl Fn(i64) -> Option<String>) -> Option<String> {
    let (mut out, mut rest) = (String::new(), format);
    while let Some((before, (part, after))) = rest.split_once('[').and_then(|(b, r)| Some((b, r.split_once(']')?))) {
        out += before;
        out += &match part {
            "SP" => " ".to_string(),
            "LF" => "\n".to_string(),
            _ => value(part.strip_prefix("20201<")?.split(',').next()?.parse().ok()?)?,
        };
        rest = after;
    }
    out += rest;
    Some(out.trim().to_string())
}

/// The point of a box with this number: the corners, the middles of the edges, the middle.
fn on_box([left, bottom, right, top]: [f64; 4], number: i64) -> Option<(f64, f64)> {
    let (across, up) = ((left + right) / 2.0, (bottom + top) / 2.0);
    let points = [(left, top), (right, top), (left, bottom), (right, bottom), (across, top), (across, bottom), (left, up), (right, up), (across, up)];
    points.get(usize::try_from(number - 1).ok()?).copied()
}

/// Where the place of a text of a function is measured from, seen from its insertion point: a point of its box or the
/// connection point `pin` it is about.
fn measured_from(frame: Option<[f64; 4]>, reference: Option<i64>, property: Option<i64>, pin: Option<(f64, f64)>) -> (f64, f64) {
    if let Some(at) = frame.zip(reference).and_then(|(frame, number)| on_box(frame, number)) {
        return at;
    }
    let of_pin = reference == Some(CONNECTION_POINT) || property == Some(PIN_NAME);
    pin.filter(|_| of_pin).unwrap_or_default()
}

/// The place of a text that is `at` on the page unless its coordinates themselves are those of the page.
fn on_page(which: Option<i64>, own: (f64, f64), at: (f64, f64)) -> (f64, f64) {
    let which = which.unwrap_or_default();
    (if which & 1 != 0 { own.0 } else { at.0 }, if which & 2 != 0 { own.1 } else { at.1 })
}

/// `=A.B+O-G:1` with other signs; `None` for a tag of another structure: how the source writes it is not known.
fn with_signs(tag: &str, signs: &BTreeMap<&str, String>) -> Option<String> {
    let plain = |t: &str, not: &str| !t.is_empty() && !t.contains(|c| not.contains(c));
    let (rest, pin) = tag.trim().strip_prefix('=')?.split_once(':')?;
    let (rest, device) = rest.split_once('-')?;
    let (plant, location) = rest.split_once('+').unwrap_or((rest, ""));
    if !plain(plant, "=+-:#") || !location.is_empty() && !plain(location, "=+-:#.") || !plain(device, "=+-:#") || !plain(pin, "=+:#") {
        return None;
    }
    let sign = |name: &str| signs.get(name).cloned().unwrap_or_default();
    let plant = plant.replace('.', &sign("PlantDesignationSub"));
    Some([sign("PlantDesignationMain"), plant, sign("MountingLocationMain"), location.into(), sign("DeviceTag"), device.into(), sign("ConnectionDesignation"), pin.into()].concat())
}

/// The texts of one object by their numbers.
struct Texts<'p> {
    all: BTreeMap<i64, (Placeholder, &'p [Prop])>,
    /// Of parts named one below the other: which one a text shows.
    nth: HashMap<i64, usize>,
    /// By how much the project shows texts larger.
    enlarged: f64,
}

fn is_part_field(property: i64) -> bool {
    (22000..23000).contains(&property)
}

impl<'p> Texts<'p> {
    /// `panel`: how much smaller than the panel its layout is drawn, 1 on other pages. There only a height of its own in
    /// a column that has its place on the page is as large as the panel, others and that of a layer are heights on paper.
    fn read(p: &'p [Prop], placeholder: impl Fn(&[Prop]) -> Placeholder, enlarged: f64, panel: f64) -> Texts<'p> {
        let texts = p.iter().filter(|q| q.id == SHOWN).filter_map(|q| if let Value::Object(CLASS, o) = &q.value { Some((o.int(NUMBER)?, (placeholder(o), o.as_slice()))) } else { None });
        let all: BTreeMap<i64, (Placeholder, &[Prop])> = texts.collect();
        let (mut nth, mut count) = (HashMap::new(), HashMap::<i64, usize>::new());
        for (&number, (t, _)) in &all {
            if let Some(property) = t.property.filter(|&p| is_part_field(p) && t.index == 0) {
                let n = count.entry(property).or_default();
                nth.insert(number, *n);
                *n += 1;
            }
        }
        let mut texts = Texts { all, nth, enlarged };
        let on_page = |texts: &Texts, n: i64| texts.column(n).last().is_some_and(|first| texts.all[first].1.int(ON_PAGE).unwrap_or_default() != 0);
        let own_height = |p: &[Prop]| p.iter().any(|q| q.id == FORMAT && matches!(&q.value, Value::Object(_, f) if f.float(HEIGHT).is_some_and(|h| h != 0.0)));
        let large: Vec<i64> = texts.all.iter().filter(|(&n, t)| panel != 1.0 && own_height(t.1) && on_page(&texts, n)).map(|(&n, _)| n).collect();
        for n in large {
            texts.all.entry(n).and_modify(|t| t.0.height /= panel);
        }
        texts
    }

    fn below(&self, number: i64) -> Option<i64> {
        let Value::RefWith(_, _, other) = self.all.get(&number)?.1.value(BELOW)? else { return None };
        let other = i64::from(*other);
        (other != number && self.all.contains_key(&other)).then_some(other)
    }

    /// A text, the one it follows and so on up to the first one.
    fn column(&self, number: i64) -> Vec<i64> {
        let mut column = vec![number];
        while let Some(next) = self.below(column[column.len() - 1]).filter(|n| !column.contains(n)) {
            column.push(next);
        }
        column
    }

    /// The anchor of a text: left, middle or right like the first one of its column.
    fn anchor(&self, number: i64) -> i64 {
        let column = self.column(number);
        let [own, first] = [number, column[column.len() - 1]].map(|n| self.all[&n].0.anchor);
        if (1..=15).contains(&own) && (1..=15).contains(&first) { (own - 1) / 3 * 3 + (first - 1) % 3 + 1 } else { own }
    }

    /// The angle of a text in radians: that of the first one of its column.
    fn angle(&self, number: i64) -> f64 {
        let column = self.column(number);
        self.all[&column[column.len() - 1]].0.angle
    }

    /// The place of a text: `own` for the first one of a column. The others follow without a gap, all of them below it or
    /// all above it as the first one is turned.
    fn place(&self, number: i64, own: &impl Fn(&Placeholder, &[Prop]) -> (f64, f64), lines: &impl Fn(i64) -> usize) -> (f64, f64) {
        let column = self.column(number);
        let first = &self.all[&column[column.len() - 1]];
        let upwards = first.1.int(REFERS).unwrap_or_default() & UPWARDS != 0;
        let extent = |n: i64| extent(self.all[&n].0.anchor, self.all[&n].0.height * self.enlarged, lines(n));
        let (x, y) = own(&first.0, first.1);
        // The first text to be seen takes the place where the column begins, on the side its first entry has.
        let seen = column.iter().rposition(|&n| lines(n) > 0).unwrap_or_default();
        let moved: f64 = column[..=seen].windows(2).map(|c| (extent(c[0]), extent(c[1]))).map(|(own, other)| if upwards { other.0 + own.1 } else { -other.1 - own.0 }).sum();
        let begin = column[seen];
        let of_first = symbols::extent(first.0.anchor, self.all[&begin].0.height * self.enlarged, lines(begin));
        let moved = moved + of_first.0 - extent(begin).0;
        let (sin, cos) = first.0.angle.sin_cos();
        (x - moved * sin, y + moved * cos)
    }
}

/// What the texts of functions look up in others.
#[derive(Default)]
struct Shared<'a> {
    /// The parts of a device by their place in it.
    parts: HashMap<&'a str, BTreeMap<u16, &'a str>>,
    main: HashMap<&'a str, u32>,
    /// The fields of a part by its number.
    fields: HashMap<String, Fields>,
    /// The signs of symbolic addresses, if the project has its own.
    signs: Option<BTreeMap<&'static str, String>>,
}

/// A text of a function: its property, what it says and where.
type Shown = (i64, String, (f64, f64));

/// Two properties that say the same at one place are one text; the values of one property stand below each other.
fn one_text(a: &Shown, b: &Shown) -> bool {
    a.0 != b.0 && a.1 == b.1 && (a.2 .0 - b.2 .0).abs() < 3.0 && (a.2 .1 - b.2 .1).abs() < 3.0
}

/// The parts a function names, by their place.
fn parts(p: &[Prop]) -> BTreeMap<u16, &str> {
    p.entries(TEXTS).into_iter().filter(|e| e.0 == PART && !e.2.is_empty()).rev().map(|e| (e.1, e.2)).collect()
}

/// The texts at the path of a place, left to right.
type Paths = HashMap<u32, Vec<(f64, String)>>;

impl<'a> Import<'a> {
    fn shared(&self) -> Shared<'a> {
        let mut out = Shared::default();
        for (id, f) in self.project.functions.iter() {
            for (place, number) in parts(self.function_props(id)) {
                out.parts.entry(&f.tag).or_default().entry(place).or_insert(number);
            }
            if f.readable && f.main && !f.tag.is_empty() {
                out.main.entry(&f.tag).or_insert(id);
            }
        }
        for p in self.project.tables.get("Article").into_iter().flat_map(|t| &t.records).filter_map(|r| r.props.as_deref()) {
            let fields = p.fields(TEXTS);
            let number = fields.text(PART_NUMBER).to_string();
            if !number.is_empty() {
                out.fields.entry(number).or_insert(fields);
            }
        }
        let scheme = self.settings.get("PlcProcessor.Scheme.LastUsed").filter(|s| !s.is_empty());
        let stated = |name: &str| self.settings.get(&format!("PlcProcessor.Scheme.{}.Data.SymbolicAddressFormat.Sep{name}", scheme?));
        let signs: BTreeMap<&str, String> = SIGNS.iter().map(|(name, usual)| (*name, stated(name).cloned().unwrap_or_else(|| usual.to_string()))).collect();
        out.signs = SIGNS.iter().any(|(name, usual)| signs[name] != *usual).then_some(signs);
        out
    }

    /// Texts at the paths of a page.
    fn path_texts(&self, page: u32) -> Vec<(f64, String)> {
        let texts = self.graphics.on_page(page).filter(|r| crate::graphics::TEXTS.contains(&r.class)).filter_map(|r| {
            let p = r.props.as_deref().filter(|p| p.int(LAYER) == Some(PATH_TEXTS))?;
            let Value::Point(x, _) = p.value(0xEC55)? else { return None };
            Some((*x, self.project.text(p.text(0xEC5F)?))).filter(|t| !t.1.trim().is_empty())
        });
        let mut texts: Vec<(f64, String)> = texts.collect();
        texts.sort_by(|a, b| a.0.total_cmp(&b.0));
        texts
    }

    /// The text of the path a function is in.
    fn path_text(&self, id: u32, paths: &mut Paths) -> String {
        let Some((page, pos)) = self.project.functions.get(id).and_then(|f| Some((f.page?, f.pos?))) else { return String::new() };
        let by_frame = |f: &Form, x: f64| {
            let mut right = f.columns.0;
            let widths = &f.columns.1;
            (widths.len() > 1).then(|| widths[..widths.len() - 1].iter().take_while(|w| {
                right += **w;
                x >= right
            }).count())
        };
        let name = self.frame_name(page);
        let path = |x: f64| self.with_frame(&name, |f| by_frame(f, x)).flatten().unwrap_or((x / PATH).max(0.0) as usize);
        let own = path(pos.0);
        let texts = paths.entry(page).or_insert_with(|| self.path_texts(page));
        texts.iter().find(|t| path(t.0) == own).map(|t| t.1.clone()).unwrap_or_default()
    }

    /// The same function on other pages, if all that have a value have the same one.
    fn of_counterpart(&self, id: u32, mut value: impl FnMut(u32) -> String) -> String {
        let mut values: Vec<String> = self.counterparts(id).into_iter().map(&mut value).filter(|v| !v.is_empty()).collect();
        values.dedup();
        if values.len() == 1 { values.remove(0) } else { String::new() }
    }

    /// What a channel is wired to as its symbolic address.
    fn symbolic(&self, id: u32, f: &Function, property: i64, signs: Option<&BTreeMap<&str, String>>) -> Shows {
        let target = |id: u32, with_pin: bool| match self.plc.target(id, 0) {
            Target::Device { tag, with_pin: full } => if with_pin { full } else { tag },
            _ => String::new(),
        };
        let with_pin = signs.is_some();
        let mut found = target(id, with_pin);
        if property == SYMBOLIC[1] && found.is_empty() {
            found = self.of_counterpart(id, |o| target(o, with_pin));
        }
        match signs {
            _ if found.is_empty() => Ok(found),
            Some(signs) => with_signs(&found, signs).ok_or("text with a symbolic address whose format is not known"),
            None if property == SYMBOLIC[0] => Err("text with a symbolic address whose format is not known"),
            None => {
                // Without the plant and location of its own page.
                let page = f.page.and_then(|p| self.project.pages.get(p));
                for (sign, name, next) in page.map(|p| [("=", p.plant.as_str(), "+-"), ("+", p.location.as_str(), "-")]).into_iter().flatten() {
                    let own = format!("{sign}{name}");
                    if let Some(i) = found.find(&own).filter(|&i| !name.is_empty() && (sign == "+" || i == 0) && found[i + own.len()..].starts_with(|c| next.contains(c))) {
                        found.replace_range(i..i + own.len(), "");
                    }
                }
                Ok(found)
            }
        }
    }

    /// The value a text of a function shows.
    fn shown_value(&self, id: u32, f: &'a Function, (property, index): (i64, i64), nth: usize, shared: &Shared<'a>, paths: &mut Paths) -> Shows {
        let p = self.function_props(id);
        let fields = p.fields(TEXTS);
        let pins = || f.pins.iter().map(|n| n.trim());
        let pin = |i: i64| usize::try_from(i - 1).ok().and_then(|i| f.pins.get(i)).map(|n| n.trim()).unwrap_or_default();
        let at = |p: &'a [Prop]| {
            let of = |list: u16| p.entries(list).into_iter().find(|e| i64::from(e.0) == property && i64::from(e.1) == index && !e.2.is_empty()).map(|e| e.2);
            of(TEXTS).or_else(|| of(TAG)).unwrap_or_default().to_string()
        };
        let part = |n: Option<usize>, place: i64| {
            let own = parts(p);
            let all = if own.is_empty() { shared.parts.get(f.tag.as_str()).cloned().unwrap_or_default() } else { own };
            let number = match n {
                Some(n) => all.values().nth(n).copied(),
                None => u16::try_from(place).ok().and_then(|i| all.get(&i)).copied(),
            };
            number.and_then(|n| shared.fields.get(n))
        };
        let mut value = match property {
            PICTURE => String::new(),
            _ if is_part_field(property) => {
                let n = usize::try_from(index - 1).unwrap_or(nth);
                part(Some(n), 0).map(|f| f.text(property as u16).to_string()).unwrap_or_default()
            }
            PIN_NAME => pin(index).to_string(),
            20036 | 20038 => {
                let mut named = pins().filter(|n| !n.is_empty());
                let first = named.next().unwrap_or_default();
                if named.next().is_some() {
                    return Err("text with the names of several connection points");
                }
                first.to_string()
            }
            20200 | 20193 | 20194 => {
                let field = match property { 20200 => 22002, 20193 => 22004, _ => 22005 };
                part(None, if index == 0 { 1 } else { index }).map(|f| f.text(field).to_string()).unwrap_or_default()
            }
            20431 => fields.text(PLUG).to_string(),
            20435 => {
                let name = if index > 0 { pin(index) } else if f.pins.len() == 1 { pin(1) } else { "" };
                // With the name of the bus where its connections have that.
                let full = self.plug(id, f);
                let plug = if full == f.plug.trim().trim_start_matches('-') { f.plug.trim() } else { &full };
                if name.is_empty() || plug.is_empty() { name.to_string() } else { format!("{plug}:{name}") }
            }
            20211 => f.tag.find('-').map(|i| f.tag[i..].to_string()).unwrap_or_default(),
            20071 => {
                let [count, size, u] = CABLE.map(|id| fields.text(id).trim());
                match unit(u, &["0", "1"]) {
                    _ if count.is_empty() => String::new(),
                    _ if size.is_empty() => format!("{count}x"),
                    Some(unit) => format!("{count}x{size} {unit}"),
                    None => return Err("text with a cross-section in a unit that is not known"),
                }
            }
            SECTION => section(&fields)?,
            BLOCK => {
                let of = |list: u16| p.entries(list).into_iter().find(|e| e.0 == BLOCK_FORMAT && i64::from(e.1) == index && !e.2.trim().is_empty()).map(|e| e.2);
                let Some(format) = of(TEXTS).or_else(|| of(TAG)) else { return Ok(String::new()) };
                let known = block(format, |e| if e == SYMBOLIC[1] { self.shown_value(id, f, (e, 0), 0, shared, &mut Paths::new()).ok() } else { None });
                known.ok_or("text of several properties with one that is not known")?
            }
            20029 | 20039 => {
                let texts: Vec<&str> = p.iter().filter(|q| q.id == PIN_TEXTS).map(|q| if let Value::Text(t) = &q.value { t.trim() } else { "" }).collect();
                if property == 20029 {
                    usize::try_from(index.max(1) - 1).ok().and_then(|i| texts.get(i)).copied().unwrap_or_default().to_string()
                } else {
                    texts.into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ")
                }
            }
            _ => at(p),
        };
        if value.is_empty() {
            let marks = |q: u16| self.text_props(id, property, index).and_then(|t| t.int(q));
            match property {
                ADDITIONAL => {
                    value = shared.main.get(f.tag.as_str()).filter(|&&m| m != id).map(|&m| at(self.function_props(m))).unwrap_or_default();
                    if !value.is_empty() && marks(MARKS).unwrap_or_default() & OWN_ONLY != 0 {
                        return Err("text with a value of the main function that the source does not show");
                    }
                }
                PATH_TEXT => {
                    value = self.of_counterpart(id, |o| self.path_text(o, paths));
                    if !value.is_empty() && marks(REFERS) == Some(NOT_SHOWN) {
                        return Err("text of the path of a function shown again that the source does not show");
                    }
                }
                p if SYMBOLIC.contains(&p) => value = self.symbolic(id, f, p, shared.signs.as_ref())?,
                TAG_SHOWN => value = f.tag.clone(),
                _ => {}
            }
        }
        Ok(self.project.text(&value).trim().to_string())
    }

    /// The text of a function that shows a property.
    fn text_props(&self, id: u32, property: i64, index: i64) -> Option<&'a [Prop]> {
        self.function_props(id).iter().filter(|q| q.id == SHOWN).find_map(|q| match &q.value {
            Value::Object(CLASS, o) if o.int(0xED63) == Some(property) && o.int(0xED64).unwrap_or_default() == index => Some(o.as_slice()),
            _ => None,
        })
    }

    /// Whether the program shows the address at this symbol.
    fn shows_address(&self, id: u32) -> bool {
        let Some(&(sheet, index)) = self.placed.get(&format!("F{id}")) else { return true };
        let d = &self.out.definitions[&self.out.pages[sheet].placements[index].definition];
        let field = d.graphics.iter().any(|g| matches!(g, Graphic::Field { kind: FieldKind::Label, .. }));
        field || matches!(d.function, model::Function::Terminal | model::Function::Interruption | model::Function::Plc) && d.plc_channels.is_empty()
    }

    pub(super) fn texts(&mut self) {
        let shared = self.shared();
        let mut paths = Paths::new();
        let mut functions: Vec<(u32, &'a Function)> = self.project.functions.iter().filter(|(_, f)| f.readable && !f.only_3d).collect();
        functions.sort_by_key(|f| f.0);
        for (id, f) in functions {
            let (Some(pos), Some(&sheet)) = (f.pos, f.page.and_then(|p| self.sheets.get(&p))) else { continue };
            let texts = Texts::read(self.function_props(id), |p| self.placeholder(p, f.page), self.enlarged(), self.panel_scale(f.page));
            if texts.all.is_empty() {
                continue;
            }
            let values: BTreeMap<i64, Shows> = texts.all.iter().map(|(&n, (t, _))| {
                let value = t.property.map(|property| self.shown_value(id, f, (property, t.index), texts.nth.get(&n).copied().unwrap_or_default(), &shared, &mut paths));
                (n, value.unwrap_or_else(|| Ok(String::new())))
            }).collect();
            // A tag has its line where the sheet shows it, a cross reference where the main function is on another sheet.
            let hides_tag = self.placed.get(&format!("F{id}")).is_some_and(|&(s, i)| self.out.definitions[&self.out.pages[s].placements[i].definition].show_tag == Some(false));
            let elsewhere = shared.main.get(f.tag.as_str()).is_some_and(|&m| m != id && self.project.functions.get(m).is_some_and(|m| m.page.is_some() && m.page != f.page));
            let lines = |n: i64| match (texts.all[&n].0.property, &values[&n]) {
                (Some(TAG_SHOWN), Ok(v)) => usize::from(!v.is_empty() && !hides_tag),
                (Some(TO_MAIN), _) => usize::from(elsewhere),
                (_, Ok(v)) if !v.is_empty() => v.lines().count(),
                (property, _) => usize::from(property.is_some_and(|p| ALWAYS_A_LINE.contains(&p))),
            };
            let pins: Vec<(f64, f64)> = self.placed.get(&format!("F{id}")).map(|&(s, i)| self.out.definitions[&self.out.pages[s].placements[i].definition].pins.iter().map(|p| p.at).collect()).unwrap_or_default();
            let own = |t: &Placeholder, p: &[Prop]| {
                let pin = usize::try_from(t.index - 1).ok().and_then(|i| pins.get(i)).map(|p| (p.0, -p.1));
                let from = measured_from(f.frame, p.int(REFERENCE), t.property, pin);
                on_page(p.int(ON_PAGE), t.pos, (pos.0 + from.0 + t.pos.0, pos.1 + from.1 + t.pos.1))
            };
            let twice: HashSet<(Option<i64>, i64)> = texts.all.values().filter(|t| t.1.int(WHICH) == Some(2)).map(|t| (t.0.property, t.0.index)).collect();
            let height = self.sheet_height(f.page);
            // The symbolic address and a block with it are one text.
            let mut addresses: Vec<Shown> = Vec::new();
            for (&n, (t, p)) in &texts.all {
                let Some(property) = t.property else { continue };
                let other = p.int(WHICH) == Some(1) && twice.contains(&(t.property, t.index));
                if self.graphics.is_hidden(p.int(LAYER)) || other || BY_PROGRAM.contains(&property) && (property != ADDRESS || self.shows_address(id)) {
                    continue;
                }
                let value = match &values[&n] {
                    Ok(v) if v.is_empty() => continue,
                    Ok(_) if NEVER.contains(&property) => {
                        self.find(LossKind::Note, "text with a property the source does not show", property.to_string());
                        continue;
                    }
                    Ok(v) => v.clone(),
                    Err(why) => {
                        self.find(LossKind::Missing, why, self.place(f));
                        continue;
                    }
                };
                let at = texts.place(n, &own, &lines);
                if SYMBOLIC.contains(&property) || property == BLOCK {
                    let address = (property, value.clone(), at);
                    if addresses.iter().any(|a| one_text(a, &address)) {
                        continue;
                    }
                    addresses.push(address);
                }
                self.put(sheet, t, (texts.anchor(n), texts.angle(n)), at, value, height);
            }
        }
        self.texts_of_points();
    }

    /// A place for a text as the page shows it.
    fn placeholder(&self, p: &[Prop], page: Option<u32>) -> Placeholder {
        let (t, scale) = (self.graphics.placeholder(p), page.and_then(|id| self.project.pages.get(id)).map_or(1.0, |p| p.scale));
        Placeholder { pos: (t.pos.0 / scale, t.pos.1 / scale), height: t.height / self.drawn_scale(page), ..t }
    }

    fn panel_scale(&self, page: Option<u32>) -> f64 {
        page.and_then(|id| self.project.pages.get(id)).filter(|p| p.kind == Some(LAYOUT)).map_or(1.0, |p| p.scale)
    }

    fn put(&mut self, sheet: usize, t: &Placeholder, (anchor, angle): (i64, f64), pos: (f64, f64), text: String, height: f64) {
        let text = self.text(&Text { pos, text, height: t.height, on_paper: false, angle, anchor, color: None, bold: false, italic: false, of: None }, height);
        self.out.pages[sheet].texts.push(text);
    }

    /// Cross-section, color and others at the points that define a connection.
    fn texts_of_points(&mut self) {
        let mut points: Vec<_> = self.project.potentials.iter().filter(|(_, p)| p.readable).collect();
        points.sort_by_key(|p| p.0);
        for (id, point) in points {
            let (Some(pos), Some(&sheet)) = (point.pos, point.page.and_then(|p| self.sheets.get(&p))) else { continue };
            let props = self.project.tables.get("Potential").and_then(|t| t.get(id)?.props.as_deref()).unwrap_or_default();
            let texts = Texts::read(props, |p| self.placeholder(p, point.page), self.enlarged(), self.panel_scale(point.page));
            let fields = props.fields(TEXTS);
            let value = |t: &Placeholder| match t.property {
                Some(SECTION) => section(&fields),
                Some(p) => Ok(u16::try_from(p).map(|p| self.project.text(fields.text(p)).trim().to_string()).unwrap_or_default()),
                None => Ok(String::new()),
            };
            let values: BTreeMap<i64, Shows> = texts.all.iter().map(|(&n, (t, _))| (n, value(t))).collect();
            let lines = |n: i64| values[&n].as_ref().map_or(0, |v| v.lines().count());
            let height = self.sheet_height(point.page);
            for (&n, (t, p)) in &texts.all {
                if self.graphics.is_hidden(p.int(LAYER)) {
                    continue;
                }
                match &values[&n] {
                    Ok(v) if v.is_empty() => {}
                    Ok(v) => {
                        let at = texts.place(n, &|t, _| (pos.0 + t.pos.0, pos.1 + t.pos.1), &lines);
                        self.put(sheet, t, (texts.anchor(n), texts.angle(n)), at, v.clone(), height);
                    }
                    Err(why) => {
                        let place = self.sheet_name(point.page);
                        self.find(LossKind::Missing, why, place);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
