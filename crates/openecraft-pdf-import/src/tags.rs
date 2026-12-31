//! Reads the tags of the devices and the names of their connections from the texts of a page.
//!
//! Plans write the tag of a device beside its symbol: at its left, above or below it, the place (`+S1`)
//! and the function (`=A1`) on lines of their own above the device (`-K1`), or left out where they are
//! those of the sheet. Only what stands there is read: with two different tags equally close a symbol
//! gets none, and a name of a connection is taken only when it and the connection are nearest to each
//! other. A wrong tag or name would join what is apart in the plan, a missing one does not.

use crate::page::{dist, holds, within, Page, Point, Rect, Segment, Text};
use crate::symbols::{Drawing, Group, Pin};
use crate::terminals;
use crate::wires::{Dir, Wiring};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// Farthest a name stands from its connection.
const NAME_DISTANCE: f64 = 5.0;
/// An upright name: its baseline from the axis of the conductor.
const COLUMN_DISTANCE: f64 = 1.5;
/// Farther to the left a tag counts only for a row of symbols with the same tag.
const LEFT_NEAR: f64 = 20.0;
/// How far an upright conductor goes beyond a row to divide it.
const ROW_CROSSED: f64 = 1.0;
/// Another text in the line of a connection.
const ROW_TEXT: f64 = 10.0;
/// Largest symbol of a terminal, and of one with a conductor in and one out.
const TERMINAL_SIZE: f64 = 3.5;
const THROUGH_SIZE: f64 = 5.0;
const THROUGH_LEG: f64 = 1.5;
/// The line of a cable: its end from the tag, at a corner, beyond the conductor it crosses.
const CABLE_NEAR: f64 = 2.5;
const CABLE_CORNER: f64 = 0.3;
const CABLE_BEYOND: f64 = 0.5;
/// Gap between the tag of a cable and its data below, in heights of the tag.
const CABLE_DATA: f64 = 0.5;
/// The title block, from the lower edge of the sheet.
pub const TITLE_BLOCK: f64 = 30.0;
/// A sign alone in a title block and its value.
const SIGN_GAP: f64 = 4.0;
/// Lines of a tag: their distance in sizes of the text, and how far apart they begin.
const LINE_GAP: f64 = 1.6;
const COLUMN: f64 = 3.0;
/// Farthest a tag is from its symbol.
const LEFT: f64 = 400.0;
const ABOVE: f64 = 60.0;
const BELOW: f64 = 30.0;
/// Different tags without a sign that show it is the way of the plan.
const UNSIGNED: usize = 3;
const BARE: usize = 5;
const BARE_SHARE: usize = 3;
/// Two tags are equally close.
const UNCLEAR: f64 = 2.0;
/// How far a tag reaches into the symbol.
const OVERLAP: f64 = 4.0;
/// The box of a place: its shortest side, and how far its text is from the corner.
const PLACE_SIDE: f64 = 15.0;
const PLACE_CORNER: f64 = 5.0;
/// The text of a group of connections: on the line of the name, and how far before it.
const GROUP_ROW: f64 = 0.3;
const GROUP_BEFORE: f64 = 40.0;
/// The box of a device: its shortest side, how far its tag is from the corner and between two dashes.
const DEVICE_SIDE: f64 = 8.0;
const DEVICE_TAG: f64 = 4.0;
const DASH_GAP: f64 = 1.6;
/// Ends of the lines of a box meet.
const BOX_TOUCH: f64 = 0.2;
/// Shortest edge of a plug box, and how far before each other its edges may end at bevelled corners.
const PLUG_EDGE: f64 = 3.0;
const PLUG_BEVEL: f64 = 3.0;

/// The box of a plug in a device.
#[derive(Clone, Debug)]
pub struct PlugBox {
    pub plug: String,
    pub frame: Rect,
}

pub fn level(t: &Text) -> bool {
    ((t.angle + 180.0).rem_euclid(360.0) - 180.0).abs() < 0.5
}

pub fn middle(r: Rect) -> Point {
    [(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0]
}

/// The characters of a tag after its sign.
pub fn word(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'.')
}

/// Level and steep lines at least `least` long: from, to and where across.
fn edges(page: &Page, least: f64, skip: impl Fn(Point, Point) -> bool) -> [Vec<[f64; 3]>; 2] {
    let mut out: [Vec<[f64; 3]>; 2] = Default::default();
    for s in page.paths.iter().flat_map(|p| &p.segments) {
        let Segment::Line(a, b) = s else { continue };
        let (dx, dy) = ((a[0] - b[0]).abs(), (a[1] - b[1]).abs());
        let k = if dy <= BOX_TOUCH && dx >= least {
            0
        } else if dx <= BOX_TOUCH && dy >= least {
            1
        } else {
            continue;
        };
        if !skip(*a, *b) {
            out[k].push([a[k].min(b[k]), a[k].max(b[k]), (a[1 - k] + b[1 - k]) / 2.0]);
        }
    }
    out
}

/// The plug boxes: around a text `-X…` the nearest lines on all sides that close to a box, no other
/// such text in it.
pub fn plug_boxes(page: &Page, w: &Wiring) -> Vec<PlugBox> {
    let names: Vec<(&str, Point)> = page.texts.iter().filter(|t| level(t)).filter_map(|t| t.text.trim().strip_prefix('-').filter(|s| s.starts_with('X') && word(s)).map(|s| (s, middle(t.bounds())))).collect();
    if names.is_empty() {
        return Vec::new();
    }
    let key = |a: Point, b: Point| [a[0], a[1], b[0], b[1]].map(|v| (v * 10.0).round() as i64);
    let wires: HashSet<[i64; 4]> = w.wires.iter().flat_map(|l| [key(l.a, l.b), key(l.b, l.a)]).collect();
    let [level, steep] = edges(page, PLUG_EDGE, |a, b| wires.contains(&key(a, b)));
    let mut out = Vec::new();
    for (plug, c) in &names {
        let near = |all: &[[f64; 3]], along: f64, across: f64, before: bool| {
            let hits = all.iter().filter(|l| l[0] <= along && along <= l[1] && if before { l[2] < across } else { l[2] > across });
            hits.min_by(|a, b| (a[2] - across).abs().total_cmp(&(b[2] - across).abs())).copied()
        };
        let (Some(left), Some(right), Some(top), Some(bottom)) = (near(&steep, c[1], c[0], true), near(&steep, c[1], c[0], false), near(&level, c[0], c[1], true), near(&level, c[0], c[1], false)) else { continue };
        let frame = [left[2], top[2], right[2], bottom[2]];
        let closes = |l: [f64; 3], from: f64, to: f64| l[0] - from <= PLUG_BEVEL && to - l[1] <= PLUG_BEVEL;
        if [top, bottom].iter().all(|l| closes(*l, frame[0], frame[2])) && [left, right].iter().all(|l| closes(*l, frame[1], frame[3])) && names.iter().filter(|n| holds(frame, n.1, 0.0)).count() == 1 {
            out.push(PlugBox { plug: plug.to_string(), frame });
        }
    }
    out
}

/// The tag of a device with everything in front of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub text: String,
    pub frame: Rect,
    /// Written without a sign as `XM1`, it tags terminals alone.
    pub terminal: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Side {
    Left,
    Above,
    Below,
}

/// What the texts say about a symbol.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tagged {
    pub tag: String,
    pub block: Option<(Rect, Side)>,
    /// Names of its connections; empty or one for each.
    pub names: Vec<String>,
    /// The number of a terminal.
    pub number: String,
    /// It has a text for the symbol as a whole that is no number.
    pub labelled: bool,
    /// The place comes from a box drawn around it, or could not be told.
    pub place_box: bool,
    pub place_unclear: bool,
    /// The pin of a plug whose device is not clear.
    pub plug_unclear: bool,
    /// Connections with several possible names: none taken, and one taken.
    pub unclear: Vec<(usize, Vec<String>)>,
    pub second: Vec<(usize, [String; 2])>,
    /// Only the tag of a part whose device is not named.
    pub part_only: String,
}

/// A device after its `-`: a letter, or a number before the letters (`15X1`). A number with a unit (`24V`)
/// is none.
fn device(s: &str) -> bool {
    let digits = s.len() - s.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let rest = &s[digits..];
    let letters = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_alphabetic()).len();
    word(s) && if digits == 0 { letters > 0 } else { digits <= 3 && (1..=3).contains(&letters) && rest[letters..].starts_with(|c: char| c.is_ascii_digit()) }
}

fn signed(s: &str, sign: char) -> bool {
    s.strip_prefix(sign).is_some_and(word)
}

/// `=K1+S1`
fn function_and_place(s: &str) -> bool {
    s.strip_prefix('=').and_then(|s| s.split_once('+')).is_some_and(|(a, b)| word(a) && word(b))
}

/// `=K1+S1-K1`, its first parts optional.
fn whole_tag(s: &str) -> bool {
    let Some((head, tail)) = s.split_once('-') else { return false };
    device(tail) && (head.is_empty() || signed(head, '=') || signed(head, '+') || function_and_place(head))
}

/// A terminal or a plug: class X of IEC 81346-2.
pub fn is_connector(tag: &str) -> bool {
    let s = tag.rsplit_once('-').map_or(tag, |t| t.1);
    let rest = s.trim_start_matches(|c: char| c.is_ascii_digit());
    s.len() - rest.len() <= 3 && rest.starts_with('X') && word(s)
}

/// A device named without a sign by its sheet: `2Q1`, `2Q1/B` with its row, `7H2/C.1`. `1L1` and `2T1` are
/// connections.
fn numbered(s: &str) -> bool {
    let (head, row) = s.split_once('/').map_or((s, None), |(a, b)| (a, Some(b)));
    let rest = head.trim_start_matches(|c: char| c.is_ascii_digit());
    let end = rest.trim_start_matches(|c: char| c.is_ascii_uppercase());
    let (sheet, class) = (head.len() - rest.len(), &rest[..rest.len() - end.len()]);
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let in_row = |r: &str| r.starts_with(|c: char| c.is_ascii_uppercase()) && (r.len() == 1 || r[1..].strip_prefix('.').is_some_and(digits));
    (1..=3).contains(&sheet) && (1..=3).contains(&class.len()) && digits(end) && row.map_or(!matches!(class, "L" | "T"), in_row)
}

/// How a plan writes the tags of its devices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    /// `-K1`
    Signed,
    /// `2Q1/B`, without a sign and with the number of the sheet.
    BySheet,
    /// `Q101` for most devices, with a sign for a few at most.
    Bare,
}

/// The style of the pages. Without a sign it takes several tags of one kind, and hardly any other.
pub fn style<'a>(pages: impl Iterator<Item = &'a Page>) -> Style {
    let mut found: [BTreeSet<&str>; 3] = Default::default();
    for page in pages {
        for t in page.texts.iter().filter(|t| level(t) && t.at[1] < page.height - TITLE_BLOCK) {
            let s = t.text.trim();
            let kinds = [whole_tag(s) && !is_connector(s), numbered(s), bare_tag(s) && !is_connector(s)];
            for k in (0..3).filter(|k| kinds[*k]) {
                found[k].insert(s);
            }
        }
    }
    let [signed, by_sheet, bare] = found.map(|f| f.len());
    if signed == 0 && by_sheet >= UNSIGNED {
        Style::BySheet
    } else if bare >= BARE && bare >= BARE_SHARE * signed {
        Style::Bare
    } else {
        Style::Signed
    }
}

/// `Q101`, `KM201A`, `X10`, `LSL101`: the letter of a class of devices that hardly a connection begins with, or several.
fn bare_tag(s: &str) -> bool {
    let rest = s.trim_start_matches(|c: char| c.is_ascii_uppercase());
    let end = rest.trim_start_matches(|c: char| c.is_ascii_digit());
    let letters = s.len() - rest.len();
    let class = s.starts_with(['B', 'F', 'G', 'H', 'K', 'M', 'P', 'Q', 'S', 'T', 'X']) || letters >= 3;
    class && (1..=4).contains(&letters) && (1..=4).contains(&(rest.len() - end.len())) && (end.is_empty() || end.len() == 1 && end.as_bytes()[0].is_ascii_uppercase())
}

/// The name of a connection: `13`, `A1`, `1.2`, `PE`.
fn connection_name(s: &str) -> bool {
    if matches!(s, "PE" | "N" | "U" | "V" | "W") {
        return true;
    }
    let digits = |s: &str| s.len() - s.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let letters = |s: &str| s.len() - s.trim_start_matches(|c: char| c.is_ascii_alphabetic()).len();
    let n = letters(s);
    let rest = &s[n..];
    let d = digits(rest);
    if n > 3 || !(1..=3).contains(&d) {
        return false;
    }
    let mut rest = &rest[d..];
    if let Some(r) = rest.strip_prefix('.') {
        let d = digits(r);
        if !(1..=2).contains(&d) {
            return false;
        }
        rest = &r[d..];
    }
    rest.len() <= 2 && letters(rest) == rest.len()
}

/// `3x14AWG`, `3 G 1,5`
fn cable_data(s: &str) -> bool {
    let c: Vec<char> = s.chars().collect();
    let digit = |k: Option<usize>| k.is_some_and(|k| c[k].is_ascii_digit());
    (0..c.len()).any(|k| {
        let near = |mut it: Box<dyn Iterator<Item = usize>>| it.find(|i| !c[*i].is_whitespace());
        matches!(c[k], 'x' | 'X' | 'G') && digit(near(Box::new((0..k).rev()))) && digit(near(Box::new(k + 1..c.len())))
    })
}

/// Level or upright.
fn squarely(t: &Text) -> bool {
    let m = t.angle.rem_euclid(90.0);
    !(0.5..=89.5).contains(&m)
}

pub fn from_frame(p: Point, r: Rect) -> f64 {
    (r[0] - p[0]).max(0.0).max(p[0] - r[2]).hypot((r[1] - p[1]).max(0.0).max(p[1] - r[3]))
}

pub fn between(a: Rect, b: Rect) -> f64 {
    (a[0] - b[2]).max(0.0).max(b[0] - a[2]).hypot((a[1] - b[3]).max(0.0).max(b[1] - a[3]))
}

/// The only one of the values with this sign in the title block: whole texts (`=A1`) and a sign alone with its value
/// at its right.
fn of_sheet(page: &Page, sign: char) -> String {
    let field: Vec<&Text> = page.texts.iter().filter(|t| level(t) && t.at[1] >= page.height - TITLE_BLOCK).collect();
    let mut found: BTreeSet<String> = field.iter().map(|t| t.text.trim()).filter(|s| signed(s, sign)).map(str::to_string).collect();
    for t in field.iter().filter(|t| t.text.trim().chars().eq([sign])) {
        let end = t.at[0] + t.width;
        let row = (0.3 * if t.size > 0.0 { t.size } else { 2.0 }).max(0.5);
        let right = field.iter().filter(|n| word(n.text.trim()) && (n.at[1] - t.at[1]).abs() <= row && (-0.5..=SIGN_GAP).contains(&(n.at[0] - end)));
        if let Some(n) = right.min_by(|a, b| a.at[0].total_cmp(&b.at[0])) {
            found.insert(format!("{sign}{}", n.text.trim()));
        }
    }
    if found.len() == 1 { found.pop_first().unwrap_or_default() } else { String::new() }
}

/// The function `=…` of the sheet in its title block.
pub fn sheet_function(page: &Page) -> String {
    of_sheet(page, '=')
}

/// The tags on a page. One without a sign gets it where the plan has both.
pub fn blocks(page: &Page, style: Style) -> Vec<Block> {
    if style == Style::BySheet {
        let texts = page.texts.iter().filter(|t| level(t) && t.at[1] < page.height - TITLE_BLOCK).map(|t| (t.text.trim(), t.bounds()));
        return texts.filter(|(s, _)| numbered(s) || is_connector(s) && s.ends_with(|c: char| c.is_ascii_digit())).map(|(s, frame)| Block { text: s.into(), frame, terminal: !numbered(s) }).collect();
    }
    let texts: Vec<&Text> = page.texts.iter().filter(|t| level(t) && !t.text.trim().is_empty()).collect();
    let column = |a: &Text, b: &Text| (a.at[0] - b.at[0]).abs() <= COLUMN || a.width > 0.0 && b.width > 0.0 && (a.at[0] + a.width - b.at[0] - b.width).abs() <= COLUMN;
    let mut out = Vec::new();
    for t in &texts {
        let mut text = t.text.trim().to_string();
        if !whole_tag(&text) || t.at[1] >= page.height - TITLE_BLOCK {
            continue;
        }
        let (mut frame, mut lowest) = (t.bounds(), *t);
        for _ in 0..2 {
            let mut above = texts.iter().filter(|o| {
                let s = o.text.trim();
                let up = lowest.at[1] - o.at[1];
                !std::ptr::eq(**o, lowest) && (signed(s, '+') || signed(s, '=') || function_and_place(s)) && (o.size - lowest.size).abs() < 0.3 && column(o, lowest) && up > 0.0 && up <= LINE_GAP * lowest.size
            });
            let (Some(o), None) = (above.next(), above.next()) else { break };
            let s = o.text.trim();
            if s.starts_with('=') && text.contains('=') || s.starts_with('+') && text.starts_with('=') || s.contains('+') && text.contains('+') {
                break;
            }
            text.insert_str(0, s);
            let r = o.bounds();
            frame = [frame[0].min(r[0]), frame[1].min(r[1]), frame[2].max(r[2]), frame[3]];
            lowest = o;
        }
        out.push(Block { text, frame, terminal: false });
    }
    if style == Style::Bare {
        let bare = texts.iter().filter(|t| t.at[1] < page.height - TITLE_BLOCK && bare_tag(t.text.trim()));
        out.extend(bare.map(|t| Block { text: format!("-{}", t.text.trim()), frame: t.bounds(), terminal: false }));
        return out;
    }
    // `K1` as large as the tags names the device `-K1` of the sheet. Without one it is not clear, and no other tag is
    // that of the symbol beside it.
    let sizes: Vec<f64> = texts.iter().filter(|t| whole_tag(t.text.trim())).map(|t| t.size).collect();
    let coils = ["A1", "A2"].iter().all(|s| texts.iter().any(|t| t.text.trim() == *s));
    for t in texts.iter().filter(|t| t.at[1] < page.height - TITLE_BLOCK && without_sign(t.text.trim(), coils) && sizes.iter().any(|s| (s - t.size).abs() < 0.1)) {
        let tag = format!("-{}", t.text.trim());
        let known = out.iter().any(|b| b.text == tag);
        out.push(Block { text: if known { tag } else { String::new() }, frame: t.bounds(), terminal: false });
    }
    out
}

/// `K1`, a letter that stands for devices and hardly for connections; `A2` only where no `A1` and `A2` of coils are.
fn without_sign(s: &str, coils: bool) -> bool {
    s.strip_prefix('A').filter(|_| !coils).or_else(|| s.strip_prefix(['B', 'D', 'F', 'G', 'H', 'K', 'M', 'P', 'Q', 'R', 'S', 'T', 'Y'])).is_some_and(|n| (1..=3).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_digit()))
}

/// The tags of cables: at the end of a single line across conductors that is joined with nothing. They name no
/// device.
fn cable_tags(page: &Page, w: &Wiring, blocks: &[Block]) -> BTreeSet<usize> {
    // The tag with its data below, where the line often begins.
    let reach: Vec<Rect> = blocks.iter().map(|b| {
        let mut r = b.frame;
        let mut data = page.texts.iter().filter(|t| level(t) && cable_data(&t.text)).map(Text::bounds).filter(|q| (0.0..=CABLE_DATA * (r[3] - r[1])).contains(&(q[1] - r[3])) && q[0] < r[2] && q[2] > r[0]);
        if let (Some(q), None) = (data.next(), data.next()) {
            r = [r[0].min(q[0]), r[1], r[2].max(q[2]), q[3]];
        }
        r
    }).collect();
    let wire_of: HashMap<usize, usize> = w.wires.iter().enumerate().flat_map(|(k, l)| l.paths.iter().map(move |p| (*p, k))).collect();
    let free = |own: usize, q: Point| {
        page.paths.iter().enumerate().filter(|(i, _)| *i != own).flat_map(|(_, p)| &p.segments).all(|s| match s {
            Segment::Line(a, b) => crate::labels::from_line(q, *a, *b) > CABLE_CORNER,
            s => from_frame(q, s.bounds()) > CABLE_CORNER,
        })
    };
    let crosses = |a: Point, b: Point, own: Option<usize>| {
        w.wires.iter().enumerate().filter(|(k, _)| Some(*k) != own).any(|(_, l)| {
            (0..2).any(|k| {
                let m = 1 - k;
                // The line stands on axis `k`, the conductor runs along it.
                (a[k] - b[k]).abs() <= 0.05 && (l.a[m] - l.b[m]).abs() <= 0.05 && l.a[k].min(l.b[k]) < a[k] && a[k] < l.a[k].max(l.b[k]) && a[m].min(b[m]) + CABLE_BEYOND < l.a[m] && l.a[m] < a[m].max(b[m]) - CABLE_BEYOND
            })
        })
    };
    let mut out = BTreeSet::new();
    for (i, p) in page.paths.iter().enumerate() {
        let [Segment::Line(a, b)] = p.segments[..] else { continue };
        let near: BTreeSet<usize> = (0..blocks.len()).filter(|k| from_frame(a, reach[*k]).min(from_frame(b, reach[*k])) <= CABLE_NEAR).collect();
        let wire = wire_of.get(&i).copied();
        if near.is_subset(&out) || wire.is_some_and(|k| w.nets[w.net_of[k]].wires.len() > 1) {
            continue;
        }
        if crosses(a, b, wire) && free(i, a) && free(i, b) {
            out.extend(near);
        }
    }
    out
}

/// The box of a device, drawn through or dashed, whose tag stands at the upper end of its left side.
#[derive(Clone, Debug)]
pub struct DeviceBox {
    pub tag: Rect,
    pub frame: Rect,
}

/// The boxes of devices with no other device in them: what is drawn inside is a part of the device.
pub fn device_boxes(page: &Page, blocks: &[Block]) -> Vec<DeviceBox> {
    let devices: Vec<&Block> = blocks.iter().filter(|b| !b.terminal && !is_connector(&b.text)).collect();
    if devices.is_empty() {
        return Vec::new();
    }
    let sides = edges(page, 0.0, |_, _| false).map(|mut all| {
        all.sort_by(|a, b| ((a[2] / BOX_TOUCH).round(), a[0]).partial_cmp(&((b[2] / BOX_TOUCH).round(), b[0])).unwrap_or(std::cmp::Ordering::Equal));
        let mut out: Vec<[f64; 3]> = Vec::new();
        for l in all {
            match out.last_mut().filter(|o| (o[2] - l[2]).abs() <= BOX_TOUCH && l[0] - o[1] <= DASH_GAP) {
                Some(o) => o[1] = o[1].max(l[1]),
                None => out.push(l),
            }
        }
        out.retain(|l| l[1] - l[0] >= DEVICE_SIDE);
        out
    });
    let [rows, columns] = &sides;
    let same = |a: f64, b: f64| (a - b).abs() <= DASH_GAP;
    let mut out = Vec::new();
    for b in devices.iter().filter(|b| !b.text.is_empty()) {
        let r = b.frame;
        let left = columns.iter().filter(|c| (-0.5..=DEVICE_TAG).contains(&(c[2] - r[2])) && c[0] - 0.5 <= r[3] && r[1] - c[0] <= DEVICE_TAG).min_by(|a, b| a[2].total_cmp(&b[2]));
        let Some(left) = left else { continue };
        let across = |y: f64| rows.iter().filter(move |l| same(l[2], y) && same(l[0], left[2])).map(|l| l[1]).collect::<Vec<_>>();
        let (top, bottom) = (across(left[0]), across(left[1]));
        let right = top.iter().filter(|x| bottom.iter().any(|b| same(**x, *b)) && columns.iter().any(|c| same(c[2], **x) && c[0] <= left[0] + DASH_GAP && c[1] >= left[1] - DASH_GAP));
        let Some(right) = right.max_by(|a, b| a.total_cmp(b)) else { continue };
        let frame = [left[2], left[0], *right, left[1]];
        if !devices.iter().any(|o| holds(frame, middle(o.frame), 0.0)) {
            out.push(DeviceBox { tag: r, frame });
        }
    }
    out
}

struct PlaceBox {
    /// Empty when several places stand at its corner.
    place: String,
    frame: Rect,
}

/// The boxes of places: all in them is at the place written at their upper left corner.
fn place_boxes(page: &Page, blocks: &[Block]) -> Vec<PlaceBox> {
    let places: Vec<(&str, Rect)> = page.texts.iter().filter(|t| level(t) && signed(t.text.trim(), '+')).map(|t| (t.text.trim(), t.bounds())).collect();
    if places.is_empty() {
        return Vec::new();
    }
    let [rows, columns] = edges(page, PLACE_SIDE, |_, _| false);
    let same = |a: f64, b: f64| (a - b).abs() <= BOX_TOUCH;
    let upright = |x: f64, y0: f64, y1: f64| columns.iter().any(|v| same(v[2], x) && same(v[0], y0) && same(v[1], y1));
    let (mut out, mut seen) = (Vec::new(), HashSet::new());
    for &[x0, x1, y0] in &rows {
        for &[u0, u1, y1] in &rows {
            if y1 - y0 < PLACE_SIDE || !same(u0, x0) || !same(u1, x1) || !upright(x0, y0, y1) || !upright(x1, y0, y1) {
                continue;
            }
            if !seen.insert([x0, y0, x1, y1].map(|v| (v * 10.0).round() as i64)) {
                continue;
            }
            let at_corner = |r: &Rect| x0 - PLACE_CORNER <= r[2] && r[2] <= x0 + 0.5 && r[1] - PLACE_CORNER <= y0 && y0 <= r[3] + 0.5;
            // A line of a tag is no place of a box.
            let of_tag = |s: &str, r: Rect| blocks.iter().any(|b| b.text != s && within(r, b.frame, 0.1));
            let found: BTreeSet<&str> = places.iter().filter(|(s, r)| at_corner(r) && !of_tag(s, *r)).map(|p| p.0).collect();
            if let Some(first) = found.first() {
                out.push(PlaceBox { place: if found.len() == 1 { first.to_string() } else { String::new() }, frame: [x0, y0, x1, y1] });
            }
        }
    }
    out
}

/// Where a tag stands beside a symbol, and how far.
fn beside(b: Rect, g: Rect) -> Option<(Side, f64)> {
    let across = b[0] <= g[2] && b[2] >= g[0];
    if b[0] < g[0] && b[2] <= g[0] + OVERLAP && b[1] <= g[3] && b[3] >= g[1] && g[0] - b[2] <= LEFT {
        Some((Side::Left, (g[0] - b[2]).max(0.0)))
    } else if b[1] < g[1] && b[3] <= g[1] + OVERLAP && across && g[1] - b[3] <= ABOVE {
        Some((Side::Above, (g[1] - b[3]).max(0.0)))
    } else if b[3] > g[3] && b[1] >= g[3] - OVERLAP && across && b[1] - g[3] <= BELOW {
        Some((Side::Below, (b[1] - g[3]).max(0.0)))
    } else {
        None
    }
}

fn with_place(tag: &str, place: &str) -> String {
    let k = tag.find('-').unwrap_or(tag.len());
    format!("{}{place}{}", &tag[..k], &tag[k..])
}

struct Sheet {
    unsigned: bool,
    blocks: Vec<Block>,
    function: String,
    place: String,
    boxes: Vec<PlaceBox>,
}

impl Sheet {
    /// A tag with the place and the function of the sheet.
    fn whole(&self, tag: &str) -> String {
        let tag = if tag.contains('+') { tag.to_string() } else { with_place(tag, &self.place) };
        if tag.starts_with('=') { tag } else { format!("{}{tag}", self.function) }
    }

    /// The tag of a symbol from the nearest block. The place is that of the tag, else that of the box around it, else
    /// that of the sheet.
    fn tag(&self, g: Rect, terminal: bool) -> Option<Tagged> {
        let mut best: BTreeMap<Side, (f64, usize)> = BTreeMap::new();
        for (k, b) in self.blocks.iter().enumerate().filter(|b| if self.unsigned { b.1.terminal == terminal } else { true }) {
            if let Some((side, d)) = beside(b.frame, g) {
                let e = best.entry(side).or_insert((d, k));
                if d < e.0 {
                    *e = (d, k);
                }
            }
        }
        let mut near: Vec<(f64, usize, Side)> = best.into_iter().map(|(s, (d, k))| (d, k, s)).collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        let &(d, k, side) = near.first()?;
        let b = &self.blocks[k];
        if b.text.is_empty() {
            return None;
        }
        if near.get(1).is_some_and(|n| n.0 - d < UNCLEAR && self.blocks[n.1].text != b.text) {
            return None;
        }
        let mut out = Tagged { tag: b.text.clone(), block: Some((b.frame, side)), ..Tagged::default() };
        if self.unsigned {
            return Some(out);
        }
        let c = middle(g);
        let around = self.boxes.iter().filter(|o| o.frame[0] < c[0] && c[0] < o.frame[2] && o.frame[1] < c[1] && c[1] < o.frame[3]);
        let size = |r: Rect| (r[2] - r[0]) * (r[3] - r[1]);
        if !out.tag.contains('+') {
            match around.min_by(|a, b| size(a.frame).total_cmp(&size(b.frame))) {
                Some(o) if o.place.is_empty() => out.place_unclear = true,
                Some(o) => {
                    out.tag = with_place(&out.tag, &o.place);
                    out.place_box = true;
                }
                None => out.tag = with_place(&out.tag, &self.place),
            }
        }
        if !out.tag.starts_with('=') {
            out.tag.insert_str(0, &self.function);
        }
        Some(out)
    }
}

fn upright_pin(p: &Pin) -> bool {
    matches!(p.dir, Some(Dir::Up | Dir::Down))
}

/// A middle and a radius.
type Circle = (Point, f64);

/// The lines and circles of the graphics of a symbol.
fn drawn(page: &Page, g: &Group) -> (Vec<(Point, Point)>, Vec<Circle>) {
    let (mut lines, mut circles) = (Vec::new(), Vec::new());
    for s in g.paths.iter().flat_map(|i| &page.paths[*i].segments) {
        match s {
            Segment::Line(a, b) => lines.push((*a, *b)),
            Segment::Circle { c, r } => circles.push((*c, *r)),
            _ => {}
        }
    }
    (lines, circles)
}

fn size(r: Rect) -> f64 {
    (r[2] - r[0]).max(r[3] - r[1])
}

/// A small symbol with a conductor in and one out at opposite sides, each with a line of its own to it: one text beside
/// it names the symbol and not a connection.
fn through(g: &Group, lines: &[(Point, Point)]) -> bool {
    let [a, b] = &g.pins[..] else { return false };
    let r = g.frame;
    let d = [(a.at[0] - b.at[0]).abs(), (a.at[1] - b.at[1]).abs()];
    let along = |k: usize| r[k + 2] - r[k] > 0.0 && d[k] >= 0.8 * (r[k + 2] - r[k]) && d[1 - k] <= 0.1;
    if size(r) > THROUGH_SIZE || !(along(0) || along(1)) {
        return false;
    }
    let k = usize::from(!along(0));
    [a, b].iter().all(|p| lines.iter().any(|(u, v)| (u[1 - k] - v[1 - k]).abs() <= 0.05 && dist(p.at, *u).min(dist(p.at, *v)) <= THROUGH_LEG))
}

/// The text is on the side of the symbol where the connection is.
fn on_side(p: Point, g: Rect, r: Rect) -> bool {
    let (t, c) = (middle(r), middle(g));
    for k in [1, 0] {
        if g[k + 2] - g[k] > 0.5 && ((p[k] - g[k]).abs() < 0.5 || (p[k] - g[k + 2]).abs() < 0.5) {
            return (t[k] - c[k]) * (p[k] - c[k]) > 0.0;
        }
    }
    true
}

/// The way from the baseline of an upright text to the feet of its letters.
fn foot(t: &Text) -> f64 {
    -t.angle.to_radians().sin()
}

/// The letters of an upright text cover the axis `x`.
fn covers(t: &Text, x: f64) -> bool {
    let end = t.at[0] - 0.7 * t.size * foot(t);
    t.at[0].min(end) < x && x < t.at[0].max(end)
}

type Names = BTreeMap<(usize, usize), String>;

struct Naming<'a> {
    page: &'a Page,
    drawing: &'a Drawing,
    unclear: Vec<((usize, usize), Vec<String>)>,
    second: Vec<((usize, usize), [String; 2])>,
}

impl Naming<'_> {
    /// The names of the connections of these symbols; those in `anywhere` on any side of theirs. A level and an upright
    /// text of different wording leave the name open when the level one is nearer.
    fn names(&mut self, groups: &[usize], anywhere: &BTreeMap<usize, String>) -> Names {
        let (page, all) = (self.page, &self.drawing.groups);
        let pins: Vec<((usize, usize), &Pin)> = groups.iter().flat_map(|g| all[*g].pins.iter().enumerate().map(move |(i, p)| ((*g, i), p))).collect();
        let axes: Vec<Point> = pins.iter().filter(|p| upright_pin(p.1)).map(|p| p.1.at).collect();
        // Within a device an upright text over the axis of a connection says what the column is for.
        let of_column = |t: &Text, r: Rect| axes.iter().any(|p| covers(t, p[0]) && r[1] - NAME_DISTANCE <= p[1] && p[1] <= r[3] + NAME_DISTANCE);
        let texts: Vec<(&str, Rect, &Text)> = page.texts.iter().filter(|t| squarely(t) && connection_name(t.text.trim()) && t.at[1] < page.height - TITLE_BLOCK).map(|t| (t.text.trim(), t.bounds(), t)).filter(|(_, r, t)| level(t) || !of_column(t, *r)).collect();
        if texts.is_empty() || pins.is_empty() {
            return Names::new();
        }
        let mut taken = HashSet::new();
        for t in page.texts.iter().filter(|t| !t.text.trim().is_empty() && squarely(t) && !level(t)) {
            let r = t.bounds();
            taken.extend(pins.iter().filter(|(_, p)| upright_pin(p) && covers(t, p.at[0]) && from_frame(p.at, r) <= NAME_DISTANCE).map(|p| p.0));
        }
        let may = |k: &(usize, usize), p: &Pin, t: &Text| if level(t) { !taken.contains(k) } else { upright_pin(p) && beside_axis(t, p.at) };
        let mut nearest = Vec::new();
        for (k, p) in &pins {
            let mut d: Vec<(f64, usize)> = texts.iter().enumerate().filter(|(_, (_, r, t))| (anywhere.contains_key(&k.0) || on_side(p.at, all[k.0].frame, *r)) && may(k, p, t)).map(|(j, (_, r, _))| (from_frame(p.at, *r), j)).collect();
            d.sort_by(|a, b| a.0.total_cmp(&b.0));
            let near: Vec<usize> = d.iter().take_while(|d| d.0 <= NAME_DISTANCE).map(|d| d.1).collect();
            let Some(&first) = near.first() else { continue };
            let words: BTreeSet<&str> = near.iter().map(|j| texts[*j].0).collect();
            if level(texts[first].2) && near.iter().any(|j| !level(texts[*j].2)) && words.len() > 1 {
                self.unclear.push((*k, words.into_iter().map(str::to_string).collect()));
            } else if d.len() == 1 || d[1].0 - d[0].0 > 0.2 {
                nearest.push((*k, p.at, first));
            }
        }
        let mut out = Names::new();
        for (k, at, j) in nearest {
            let (name, r, t) = texts[j];
            // Connections at one point are one place.
            let mut d: Vec<(f64, (usize, usize))> = pins.iter().filter(|(q, p)| (*q == k || (p.at[0] - at[0]).abs() > 0.01 || (p.at[1] - at[1]).abs() > 0.01) && may(q, p, t)).map(|(q, p)| (from_frame(p.at, r), *q)).collect();
            d.sort_by(|a, b| a.0.total_cmp(&b.0));
            if d.first().is_none_or(|d| d.1 != k) || d.len() > 1 && d[1].0 - d[0].0 <= 0.2 {
                continue;
            }
            let g = &all[k.0];
            if let Some(other) = in_row(page, at, r, name, g.frame, &drawn(page, g).1) {
                self.unclear.push((k, BTreeSet::from([name.to_string(), other]).into_iter().collect()));
                continue;
            }
            if !level(t) {
                if let Some(other) = second_on_axis(page, at, g.frame, name) {
                    self.second.push((k, [name.to_string(), other]));
                }
            }
            out.insert(k, name.to_string());
        }
        out
    }
}

/// An upright name stands with its feet beside the axis of the conductor.
fn beside_axis(t: &Text, p: Point) -> bool {
    let d = (p[0] - t.at[0]) * foot(t);
    d > 0.0 && d <= COLUMN_DISTANCE
}

/// Two upright texts on the axis of a connection, one inside the device and one outside: the other one.
fn second_on_axis(page: &Page, p: Point, hull: Rect, name: &str) -> Option<String> {
    let on: Vec<(&str, bool)> = page.texts.iter().filter(|t| !t.text.trim().is_empty() && squarely(t) && !level(t) && beside_axis(t, p)).map(|t| (t.text.trim(), t.bounds())).filter(|(_, r)| from_frame(p, *r) <= NAME_DISTANCE).map(|(s, r)| (s, (hull[1]..=hull[3]).contains(&middle(r)[1]))).collect();
    let [(a, i), (b, j)] = on[..] else { return None };
    let says = |s: &str| s != name && s.contains(|c: char| c.is_alphanumeric() || c == '+' || c == '-');
    match (i != j && a != b, says(a), says(b)) {
        (true, true, false) => Some(a.to_string()),
        (true, false, true) => Some(b.to_string()),
        _ => None,
    }
}

/// The name stands beside the line of the connection while another text of the device stands in it. A letter in a circle
/// of the symbol, as in a lamp, does not count.
fn in_row(page: &Page, p: Point, r: Rect, name: &str, hull: Rect, circles: &[(Point, f64)]) -> Option<String> {
    if (r[1]..=r[3]).contains(&p[1]) {
        return None;
    }
    let other = page.texts.iter().filter(|t| level(t)).find(|t| {
        let (s, q) = (t.text.trim(), t.bounds());
        let m = middle(q);
        !s.is_empty() && s != name && (q[1]..=q[3]).contains(&p[1]) && from_frame(p, q) <= ROW_TEXT && holds(hull, m, 0.0) && !circles.iter().any(|(c, r)| dist(m, *c) <= *r)
    })?;
    Some(other.text.trim().to_string())
}

/// The text of a group of connections before a name: `InAC` in another colour at the start of the line `L1 L2 L3`
/// makes `InAC:L2`.
fn group_text(page: &Page, name: &str, p: Point) -> Option<String> {
    let t = page.texts.iter().filter(|t| t.text.trim() == name && level(t)).min_by(|a, b| from_frame(p, a.bounds()).total_cmp(&from_frame(p, b.bounds())))?;
    let row: Vec<&Text> = page.texts.iter().filter(|u| level(u) && u.color != t.color && (u.at[1] - t.at[1]).abs() <= GROUP_ROW).collect();
    let mut found = row.iter().filter(|u| {
        let end = u.at[0] + u.width;
        let s = u.text.trim();
        word(s) && s.starts_with(|c: char| c.is_ascii_alphabetic()) && end <= t.at[0] && t.at[0] - end <= GROUP_BEFORE && !row.iter().any(|v| end < v.at[0] && v.at[0] < t.at[0])
    });
    found.next().filter(|_| found.next().is_none()).map(|u| u.text.trim().to_string())
}

/// What the texts say about the symbols with connections, by their index.
pub fn read(page: &Page, d: &Drawing, style: Style) -> BTreeMap<usize, Tagged> {
    let groups: Vec<usize> = (0..d.groups.len()).filter(|g| !d.groups[*g].pins.is_empty()).collect();
    let mut out = BTreeMap::new();
    if groups.is_empty() {
        return out;
    }
    let mut blocks = blocks(page, style);
    let cables = cable_tags(page, &d.wiring, &blocks);
    let cables: Vec<Block> = cables.into_iter().map(|k| blocks[k].clone()).collect();
    blocks.retain(|b| !cables.contains(b));
    let boxes = place_boxes(page, &blocks);
    let sheet = Sheet { unsigned: style == Style::BySheet, function: of_sheet(page, '='), place: of_sheet(page, '+'), boxes, blocks };
    let bare = if style == Style::Bare { crate::bare::assign(page, d, &groups, &sheet.blocks) } else { BTreeMap::new() };
    for (g, k) in bare {
        let b = &sheet.blocks[k];
        out.insert(g, Tagged { tag: sheet.whole(&b.text), block: Some((b.frame, Side::Left)), ..Tagged::default() });
    }
    for &g in groups.iter().filter(|_| style != Style::Bare) {
        if let Some(t) = sheet.tag(d.groups[g].frame, terminals::is_circle(page, &d.groups[g])) {
            out.insert(g, t);
        }
    }
    // A tag above a symbol or at its left is not that of the one above it too.
    let others: Vec<Rect> = out.values().filter_map(|t| t.block).filter(|b| b.1 != Side::Below).map(|b| b.0).collect();
    out.retain(|_, t| !t.block.is_some_and(|b| b.1 == Side::Below && others.contains(&b.0)));
    for g in if style == Style::Bare { Vec::new() } else { hidden(d, &out) } {
        out.remove(&g);
    }
    let all_poles = poles(d, &groups, &out);
    out.extend(all_poles);
    let plugs = plug_boxes(page, &d.wiring);
    let mut in_plug = plug_pins(&sheet, d, &groups, &plugs, &mut out);
    parts_of_boxes(page, &sheet, d, &groups, &mut out, &mut in_plug);
    // The number beside a terminal or a plug is its own.
    let named: Vec<usize> = groups.iter().copied().filter(|g| in_plug.contains_key(g) || size(d.groups[*g].frame) > TERMINAL_SIZE && !out.get(g).is_some_and(|t| is_connector(&t.tag))).collect();
    let mut naming = Naming { page, drawing: d, unclear: Vec::new(), second: Vec::new() };
    let mut names = naming.names(&named, &in_plug);
    for &g in &named {
        let (lines, circles) = drawn(page, &d.groups[g]);
        if through(&d.groups[g], &lines) && names.contains_key(&(g, 0)) != names.contains_key(&(g, 1)) {
            let number = names.remove(&(g, 0)).or_else(|| names.remove(&(g, 1))).unwrap_or_default();
            let t = out.entry(g).or_default();
            if !circles.is_empty() && number.len() <= 4 && number.bytes().all(|b| b.is_ascii_digit()) {
                t.number = number;
            } else {
                t.labelled = true;
            }
        }
    }
    for ((g, i), texts) in naming.unclear {
        if let Some(t) = out.get_mut(&g) {
            t.unclear.push((i, texts));
        }
    }
    for ((g, i), texts) in naming.second {
        if let Some(t) = out.get_mut(&g).filter(|_| names.contains_key(&(g, i))) {
            t.second.push((i, texts));
        }
    }
    for ((g, i), mut name) in names {
        let group = &d.groups[g];
        let at = group.pins[i].at;
        let mut within_plug = plugs.iter().filter(|p| holds(p.frame, at, 0.3) && within(p.frame, group.frame, 1.0));
        let plug = in_plug.get(&g).filter(|p| !p.is_empty()).cloned().or_else(|| within_plug.next().filter(|_| within_plug.next().is_none()).map(|p| p.plug.clone()));
        if let Some(front) = plug.or_else(|| group_text(page, &name, at)) {
            name = format!("{front}:{name}");
        }
        let t = out.entry(g).or_default();
        t.names.resize(group.pins.len(), String::new());
        t.names[i] = name;
    }
    for (g, number) in terminal_numbers(page, d, &groups, &out) {
        if let Some(t) = out.get_mut(&g) {
            t.number = number;
        }
    }
    out
}

/// The numbers beside terminals: a text and a terminal that are nearest to each other, no connection of a device as
/// near to the text.
fn terminal_numbers(page: &Page, d: &Drawing, groups: &[usize], tagged: &BTreeMap<usize, Tagged>) -> Vec<(usize, String)> {
    let is_terminal = |g: usize| terminals::is_circle(page, &d.groups[g]);
    let (circles, others): (Vec<usize>, Vec<usize>) = groups.iter().copied().partition(|g| is_terminal(*g));
    let own: Vec<(usize, Point)> = circles.iter().filter_map(|g| Some((*g, terminals::circle(page, &d.groups[*g])?))).collect();
    let pins: Vec<Point> = others.iter().flat_map(|g| &d.groups[*g].pins).map(|p| p.at).collect();
    let texts: Vec<(&str, Rect)> = page.texts.iter().filter(|t| squarely(t) && terminal_number(t.text.trim()) && t.at[1] < page.height - TITLE_BLOCK).map(|t| (t.text.trim(), t.bounds())).collect();
    let clearly = |mut d: Vec<(f64, usize)>| {
        d.sort_by(|a, b| a.0.total_cmp(&b.0));
        d.first().copied().filter(|n| n.0 <= NAME_DISTANCE && d.get(1).is_none_or(|m| m.0 - n.0 > 0.2))
    };
    own.iter().filter(|(g, _)| tagged.get(g).is_some_and(|t| is_connector(&t.tag))).filter_map(|(g, at)| {
        let (_, j) = clearly(texts.iter().enumerate().map(|(j, t)| (from_frame(*at, t.1), j)).collect())?;
        let (n, k) = clearly(own.iter().map(|(g, p)| (from_frame(*p, texts[j].1), *g)).collect())?;
        (k == *g && pins.iter().all(|p| from_frame(*p, texts[j].1) > n)).then(|| (*g, texts[j].0.to_string()))
    }).collect()
}

/// `7`, `L1`, `PE`
fn terminal_number(s: &str) -> bool {
    connection_name(s) && !is_connector(s)
}

/// Symbols whose tag at the left is not theirs: another device or an upright conductor lies between, or it is far away
/// without symbols of the same tag on the way.
fn hidden(d: &Drawing, tagged: &BTreeMap<usize, Tagged>) -> Vec<usize> {
    let w = &d.wiring;
    let frame = |g: usize| d.groups[g].frame;
    let row = |a: Rect, b: Rect| a[1] <= b[3] && a[3] >= b[1];
    let mut out = Vec::new();
    for (&g, t) in tagged {
        let Some((b, Side::Left)) = t.block else { continue };
        let r = frame(g);
        let chain: Vec<usize> = tagged.keys().copied().filter(|o| *o != g && b[0] <= frame(*o)[0] && frame(*o)[2] <= r[0] && row(frame(*o), r)).collect();
        let far = r[0] - b[2] > LEFT_NEAR && chain.is_empty();
        let own: HashSet<usize> = chain.iter().filter(|o| tagged[o].tag == t.tag).flat_map(|o| &d.groups[*o].pins).filter_map(|p| p.wire).map(|k| w.net_of[k]).collect();
        let crossed = || w.wires.iter().enumerate().any(|(k, l)| {
            let x = (l.a[0] + l.b[0]) / 2.0;
            (l.a[0] - l.b[0]).abs() <= 0.05 && b[2] < x && x < r[0] && l.a[1].min(l.b[1]) < r[1] - ROW_CROSSED && l.a[1].max(l.b[1]) > r[3] + ROW_CROSSED && !own.contains(&w.net_of[k])
        });
        if far || crossed() || chain.iter().any(|o| tagged[o].tag != t.tag && b[2] <= frame(*o)[0]) {
            out.push(g);
        }
    }
    out
}

/// A symbol without a tag that several symbols of one tag rest on, as the release of a motor protection switch below its
/// poles.
fn poles(d: &Drawing, groups: &[usize], out: &BTreeMap<usize, Tagged>) -> Vec<(usize, Tagged)> {
    let free = groups.iter().filter(|g| !out.contains_key(g));
    free.filter_map(|g| {
        let r = d.groups[*g].frame;
        let on: Vec<&Tagged> = out.iter().filter(|(o, _)| between(d.groups[**o].frame, r) <= 0.05).map(|o| o.1).collect();
        (on.len() >= 2 && on.iter().all(|t| t.tag == on[0].tag)).then(|| (*g, on[0].clone()))
    }).collect()
}

/// What is drawn in the box of a device gets its tag. A connector written smaller than that tag is the plug of the
/// connection beside it, one as large has a tag of its own.
fn parts_of_boxes(page: &Page, sheet: &Sheet, d: &Drawing, groups: &[usize], out: &mut BTreeMap<usize, Tagged>, in_plug: &mut BTreeMap<usize, String>) {
    if sheet.unsigned {
        return;
    }
    let high = |r: Rect| r[3] - r[1];
    for b in device_boxes(page, &sheet.blocks) {
        let Some(tag) = sheet.tag(b.frame, false).filter(|t| t.block.is_some_and(|o| o.0 == b.tag)) else { continue };
        for &g in groups.iter().filter(|g| within(d.groups[**g].frame, b.frame, 0.3)) {
            if in_plug.contains_key(&g) {
                continue;
            }
            let plug = out.get(&g).filter(|t| is_connector(&t.tag)).and_then(|t| Some((t.block?.0, t.tag.rsplit_once('-')?.1.to_string()))).filter(|p| holds(b.frame, middle(p.0), 0.0));
            if plug.as_ref().is_some_and(|p| high(p.0) > 0.9 * high(b.tag)) {
                continue;
            }
            out.insert(g, tag.clone());
            in_plug.insert(g, plug.map_or(String::new(), |p| p.1));
        }
    }
}

/// The pins drawn as symbols of their own in the box of a plug get the tag of the device around it. With the tag of
/// another device nearer to the plug, the device is not clear.
fn plug_pins(sheet: &Sheet, d: &Drawing, groups: &[usize], plugs: &[PlugBox], out: &mut BTreeMap<usize, Tagged>) -> BTreeMap<usize, String> {
    let mut found = BTreeMap::new();
    let area = |r: Rect| (r[2] - r[0]) * (r[3] - r[1]);
    for &g in groups {
        let mut inside = plugs.iter().filter(|p| within(d.groups[g].frame, p.frame, 0.3));
        let (Some(plug), None) = (inside.next(), inside.next()) else { continue };
        let mut around: Vec<Rect> = d.groups.iter().enumerate().filter(|(k, o)| *k != g && within(plug.frame, o.frame, 1.0)).map(|o| o.1.frame).collect();
        around.sort_by(|a, b| area(*a).total_cmp(&area(*b)));
        let device = around.into_iter().find_map(|r| sheet.tag(r, false).filter(|t| !is_connector(&t.tag)).map(|t| (r, t)));
        let clear = device.filter(|(r, t)| {
            let own = t.block.map(|b| b.0).unwrap_or_default();
            let near = between(own, plug.frame);
            !sheet.blocks.iter().any(|b| !is_connector(&b.text) && b.frame != own && holds(*r, middle(b.frame), 0.0) && between(b.frame, plug.frame) < near)
        });
        match clear {
            Some((_, t)) => {
                out.insert(g, t);
                found.insert(g, plug.plug.clone());
            }
            None => {
                out.insert(g, Tagged { plug_unclear: true, ..Tagged::default() });
            }
        }
    }
    found
}

/// Rows of tags above the connections of an overview, and how clearly a name is the nearest.
const HEAD_ROW: f64 = 6.0;
const HEAD_COLUMN: f64 = 1.0;
const CLEARLY: f64 = 0.5;

/// The tags and names of the connections of an overview: the tag stands at the head of the column. One without a place or
/// a function is often that of a part whose device the sheet does not name, and is not taken.
pub fn read_marks(page: &Page, d: &Drawing) -> BTreeMap<usize, Tagged> {
    let marks: Vec<(usize, Point)> = d.groups.iter().enumerate().filter(|g| g.1.mark).filter_map(|(k, g)| Some((k, g.pins.first()?.at))).collect();
    let mut out: BTreeMap<usize, Tagged> = BTreeMap::new();
    if marks.is_empty() {
        return out;
    }
    let (blocks, function) = (blocks(page, Style::Signed), of_sheet(page, '='));
    for &(g, p) in &marks {
        let above: Vec<&Block> = blocks.iter().filter(|b| b.frame[3] <= p[1]).collect();
        let row = above.iter().map(|b| b.frame[3]).fold(f64::MIN, f64::max);
        let row: Vec<&&Block> = above.iter().filter(|b| row - b.frame[3] <= HEAD_ROW && b.frame[0] <= p[0] + HEAD_COLUMN).collect();
        let left = row.iter().map(|b| b.frame[0]).fold(f64::MIN, f64::max);
        let texts: BTreeSet<&str> = row.iter().filter(|b| b.frame[0] == left).map(|b| b.text.as_str()).collect();
        let [text] = texts.into_iter().collect::<Vec<_>>()[..] else { continue };
        let t = out.entry(g).or_default();
        if text.starts_with('=') {
            t.tag = text.to_string();
        } else if text.contains('+') {
            t.tag = format!("{function}{text}");
        } else {
            t.part_only = text.to_string();
        }
    }
    let texts: Vec<(&str, Rect)> = page.texts.iter().filter(|t| level(t) && connection_name(t.text.trim()) && t.at[1] < page.height - TITLE_BLOCK).map(|t| (t.text.trim(), t.bounds())).collect();
    // The nearest one, when it is clearly nearer than the next.
    let nearest = |all: &mut dyn Iterator<Item = (f64, usize)>| {
        let mut d: Vec<(f64, usize)> = all.collect();
        d.sort_by(|a, b| a.0.total_cmp(&b.0));
        d.first().copied().filter(|n| d.get(1).is_none_or(|m| m.0 - n.0 > CLEARLY))
    };
    for &(g, p) in &marks {
        let Some((_, j)) = nearest(&mut texts.iter().enumerate().map(|(j, t)| (from_frame(p, t.1), j))).filter(|n| n.0 <= NAME_DISTANCE) else { continue };
        if nearest(&mut marks.iter().map(|m| (from_frame(m.1, texts[j].1), m.0))).is_some_and(|n| n.1 == g) {
            out.entry(g).or_default().names = vec![texts[j].0.to_string()];
        }
    }
    out
}

/// `+S1`
pub fn is_place(s: &str) -> bool {
    signed(s, '+')
}

#[cfg(test)]
mod tests;
