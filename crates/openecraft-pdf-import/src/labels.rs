//! Reads the texts beside the end of a wire that goes on elsewhere: its name and where it goes on.

use crate::page::{dist, round_to, Point, Rect, Text};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Farthest the reference stands from the end of the wire.
const REFERENCE_DISTANCE: f64 = 8.0;
const NAME_LENGTH: usize = 20;
/// Farthest a name without a reference stands.
const LONE_NAME_DISTANCE: f64 = 4.0;
/// A name in the line of the arrow: how far its baseline is off and how far it stands away.
const ROW_OFFSET: f64 = 1.0;
const ROW_DISTANCE: f64 = 15.0;
/// Widest gap between the pieces of a line of text.
const PIECE_GAP: f64 = 1.5;
/// Labels of several lines: how far a part may be, how close their frames are, how close the first is.
const BLOCK_RADIUS: f64 = 16.0;
const BLOCK_EDGE: f64 = 1.0;
const BLOCK_START: f64 = 4.0;

/// A line of text joined from its pieces.
#[derive(Clone, Debug)]
pub struct Line {
    pub text: String,
    pub at: Point,
    pub width: f64,
    pub angle: f64,
    pub size: f64,
    /// The texts of the page it consists of.
    pub ids: Vec<usize>,
}

/// What stands at the end of a wire.
#[derive(Clone, Debug, PartialEq)]
pub struct Label {
    /// Where the wire goes on; empty when nothing says so.
    pub target: String,
    pub name: Option<String>,
    pub ids: Vec<usize>,
}

/// Distance of a point from the line between two others.
pub fn from_line(p: Point, a: Point, b: Point) -> f64 {
    let d = [b[0] - a[0], b[1] - a[1]];
    let n = d[0] * d[0] + d[1] * d[1];
    let t = if n == 0.0 { 0.0 } else { (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / n).clamp(0.0, 1.0) };
    dist(p, [a[0] + t * d[0], a[1] + t * d[1]])
}

fn digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

/// `12.3`, a sheet and a column.
fn place(s: &str) -> bool {
    s.split_once('.').is_some_and(|(a, b)| digits(a) && digits(b))
}

/// `2.0/A`, a sheet, a column and the letter of a row: the first two.
pub fn before_row(s: &str) -> Option<(&str, &str)> {
    s.trim().rsplit_once('/').filter(|(a, b)| place(a) && b.len() == 1 && b.starts_with(|c: char| c.is_ascii_uppercase()))
}

/// A reference like `/2.2` or `=S1/12.3` is in the text.
fn refers(s: &str) -> bool {
    before_row(s).is_some() || s.match_indices('/').any(|(k, _)| s[k + 1..].trim_start().starts_with(|c: char| c.is_ascii_digit()))
}

/// The whole text is a reference: `2.1`, `/2.1`, `=K1/2.1`.
fn is_reference(s: &str) -> bool {
    let head = s.trim_end_matches(|c: char| c.is_ascii_digit());
    let Some(before) = head.strip_suffix('.').filter(|_| head.len() < s.len()) else { return false };
    let head = before.trim_end_matches(|c: char| c.is_ascii_digit());
    if head.len() == before.len() {
        return false;
    }
    let head = head.trim_end();
    let head = head.strip_suffix('/').unwrap_or(head).trim_end();
    head.is_empty() || is_structure(head)
}

/// `=K1` or `+S1`, not the voltage `+24VDC`.
fn is_structure(s: &str) -> bool {
    s.starts_with(['=', '+']) && !s.contains(|c: char| c.is_whitespace() || c == '/') && !is_voltage(s)
}

/// `+24VDC`, `+24`.
pub fn is_voltage(s: &str) -> bool {
    s.strip_prefix('+').is_some_and(|s| s.starts_with(|c: char| c.is_ascii_digit()) && (digits(s) || s.trim_start_matches(|c: char| c.is_ascii_digit()).starts_with('V')))
}

/// The name of a signal: `-L0:D`, `=K1-L0:D`.
fn is_name(s: &str) -> bool {
    let tail = |s: &str| s.len() > 1 && !s.contains(char::is_whitespace);
    if s.starts_with(['=', '+']) {
        return s.match_indices('-').any(|(k, _)| !s[..k].contains(|c: char| c.is_whitespace() || c == '/') && tail(&s[k..]));
    }
    s.starts_with('-') && tail(s)
}

/// `-N1 /`: the place where it goes on is missing.
fn without_target(s: &str) -> bool {
    s.trim_end().strip_suffix('/').is_some_and(|h| h.ends_with(char::is_whitespace) && !h.trim_end().is_empty())
}

/// `2.1 / -L0:2B`: the reference stands first.
fn target_first(s: &str) -> bool {
    s.split_once(" / ").map(|p| p.0.trim()).is_some_and(|l| is_reference(l) && !is_structure(l))
}

/// `+P1 /1.6`: the place and the reference there.
fn placed(s: &str) -> Option<String> {
    let (a, b) = s.trim().split_once('/')?;
    let (head, b) = (a.trim_end(), b.trim());
    (is_structure(head) && head.len() < a.len() && place(b)).then(|| format!("{head}/{b}"))
}

/// With a letter, or a voltage such as `+24`.
fn lettered(s: &str) -> bool {
    s.contains(|c: char| c.is_ascii_alphabetic()) || s.trim().strip_prefix(['+', '-']).is_some_and(digits)
}

fn short(s: &str) -> bool {
    s.chars().count() <= NAME_LENGTH
}

fn level(angle: f64) -> bool {
    angle.abs() < 0.5
}

/// The texts of a page as lines: pieces on one baseline that follow closely are one text.
pub fn lines(texts: &[Text]) -> Vec<Line> {
    let pieces: Vec<Line> = texts.iter().enumerate().map(|(k, t)| Line { text: t.text.clone(), at: t.at, width: t.width, angle: t.angle, size: t.size, ids: vec![k] }).collect();
    let (mut row, turned): (Vec<Line>, Vec<Line>) = pieces.into_iter().partition(|t| level(t.angle));
    // A name and its reference in a smaller type stand a little off each other's baseline.
    row.sort_by(|a, b| a.at[0].total_cmp(&b.at[0]));
    let high = |y: f64| y.floor() as i64;
    let mut level: Vec<Line> = Vec::new();
    let mut at: HashMap<i64, Vec<usize>> = HashMap::new();
    for t in row {
        let near = (high(t.at[1]) - 1..=high(t.at[1]) + 1).filter_map(|y| at.get(&y)).flatten().copied();
        let before = near.filter(|k| {
            let l = &level[*k];
            (t.at[1] - l.at[1]).abs() <= 0.3 && (-0.2..=PIECE_GAP).contains(&(t.at[0] - l.at[0] - l.width))
        });
        match before.min_by(|a, b| (t.at[1] - level[*a].at[1]).abs().total_cmp(&(t.at[1] - level[*b].at[1]).abs())) {
            Some(k) => {
                let l = &mut level[k];
                l.text = format!("{} {}", l.text, t.text);
                l.width = t.at[0] + t.width - l.at[0];
                l.ids.extend(t.ids);
            }
            None => {
                at.entry(high(t.at[1])).or_default().push(level.len());
                level.push(t);
            }
        }
    }
    level.sort_by(|a, b| round_to(a.at[1], 1).total_cmp(&round_to(b.at[1], 1)).then(a.at[0].total_cmp(&b.at[0])));
    let mut out = turned_lines(turned);
    out.extend(level);
    out
}

/// Turned pieces are joined only around a `/`: other neighbours may be the number of a connection
/// beside a name. Programs differ in which way they count angles, so both ways are tried.
fn turned_lines(pieces: Vec<Line>) -> Vec<Line> {
    let mut next: HashMap<usize, usize> = HashMap::new();
    let mut taken = BTreeSet::new();
    for (i, a) in pieces.iter().enumerate() {
        let (sin, cos) = a.angle.to_radians().sin_cos();
        let follows = |b: &Line| {
            let d = [b.at[0] - a.at[0], b.at[1] - a.at[1]];
            [sin, -sin].iter().any(|s| (d[0] * s - d[1] * cos).abs() <= 0.3 && (-0.2..=PIECE_GAP).contains(&(d[0] * cos + d[1] * s - a.width)))
        };
        let found = pieces.iter().enumerate().position(|(j, b)| i != j && !taken.contains(&j) && (a.angle - b.angle).abs() <= 0.5 && (b.text.trim_start().starts_with('/') || a.text.trim_end().ends_with('/')) && follows(b));
        if let Some(j) = found {
            next.insert(i, j);
            taken.insert(j);
        }
    }
    let mut out = Vec::new();
    for (i, a) in pieces.iter().enumerate().filter(|(i, _)| !taken.contains(i)) {
        let (mut t, mut k) = (a.clone(), i);
        while let Some(&j) = next.get(&k) {
            let b = &pieces[j];
            t.text = format!("{} {}", t.text, b.text);
            t.ids.extend(&b.ids);
            t.width = dist(t.at, b.at) + b.width;
            k = j;
        }
        out.push(t);
    }
    out
}

/// Distance of a point from the baseline; the nearer of both ways it may be turned.
fn from_text(p: Point, t: &Line) -> f64 {
    let (sin, cos) = t.angle.to_radians().sin_cos();
    [sin, -sin].iter().map(|s| from_line(p, t.at, [t.at[0] + t.width * cos, t.at[1] + t.width * s])).fold(f64::MAX, f64::min)
}

/// What the texts around the end `p` of a wire say, `tip` the point of the arrow there.
pub fn at_end(p: Point, lines: &[Line], tip: Point) -> Option<Label> {
    let mut near: Vec<(f64, &Line)> = lines.iter().map(|t| (from_text(p, t), t)).filter(|n| n.0 <= REFERENCE_DISTANCE).collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    let Some((_, t)) = near.iter().find(|(_, t)| refers(&t.text) || without_target(&t.text) || target_first(&t.text)) else {
        return block(p, lines, tip).or_else(|| lone_name(p, lines, tip));
    };
    let mut target = t.text.clone();
    if let Some(s) = placed(&target) {
        target = s;
    } else if target.contains(" /") {
        let (mut name, mut to) = if let Some((a, b)) = target.split_once(" / ") {
            (a.trim().to_string(), b.trim().to_string())
        } else if let Some(a) = target.trim_end().strip_suffix('/') {
            (a.trim().to_string(), String::new())
        } else {
            let (a, b) = target.split_once(" /").unwrap_or_default();
            (a.trim().to_string(), format!("/{}", b.trim()))
        };
        if is_reference(&name) && !is_reference(&to) {
            std::mem::swap(&mut name, &mut to);
        }
        return Some(Label { target: to, name: Some(name).filter(|n| !n.is_empty()), ids: t.ids.clone() });
    }
    let mut ids = t.ids.clone();
    if let Some((_, n)) = near.iter().find(|(d, n)| !refers(&n.text) && lettered(&n.text) && short(&n.text) && *d <= REFERENCE_DISTANCE / 2.0) {
        ids.extend(&n.ids);
        return Some(Label { target, name: Some(n.text.clone()), ids });
    }
    if let Some(b) = block(p, lines, tip).filter(|b| b.target == target.trim()) {
        return Some(b);
    }
    let name = name_in_row(p, lines);
    ids.extend(name.iter().flat_map(|n| &n.ids));
    Some(Label { target, name: name.map(|n| n.text.trim().to_string()), ids })
}

/// The only one of several.
fn single<T>(mut all: impl Iterator<Item = T>) -> Option<T> {
    all.next().filter(|_| all.next().is_none())
}

/// An arrow with a name but no reference: the other end is missing in the document. It is never
/// connected with another one.
fn lone_name(p: Point, lines: &[Line], tip: Point) -> Option<Label> {
    let t = single(lines.iter().filter(|t| {
        let s = t.text.trim();
        lettered(s) && !s.contains('/') && short(s) && from_text(p, t).min(from_text(tip, t)) <= LONE_NAME_DISTANCE
    }))?;
    Some(Label { target: String::new(), name: Some(t.text.trim().to_string()), ids: t.ids.clone() })
}

/// A name above the wire in the line of the arrow, farther away, as of a potential along the sheet.
fn name_in_row(p: Point, lines: &[Line]) -> Option<&Line> {
    single(lines.iter().filter(|t| {
        let s = t.text.trim();
        if !level(t.angle) || !lettered(s) || refers(s) || !short(s) || (t.at[1] - p[1]).abs() > ROW_OFFSET {
            return false;
        }
        let end = t.at[0] + t.width;
        let away = if end <= p[0] { p[0] - end } else { t.at[0] - p[0] };
        (0.0..=ROW_DISTANCE).contains(&away)
    }))
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    Slash,
    Structure,
    Target,
    Name,
}

fn part(s: &str) -> Option<(Part, String)> {
    let s = s.trim();
    let core = s.trim_matches(['/', ' ']).trim();
    let kind = if s == "/" {
        Part::Slash
    } else if is_structure(s) {
        Part::Structure
    } else if is_reference(core) && !is_structure(core) {
        return Some((Part::Target, core.to_string()));
    } else if is_name(s) && short(s) {
        Part::Name
    } else {
        return None;
    };
    Some((kind, s.to_string()))
}

fn frame(t: &Line) -> Rect {
    if level(t.angle) {
        return [t.at[0], t.at[1] - 3.0, t.at[0] + t.width, t.at[1]];
    }
    if t.size > 0.0 {
        return Text { at: t.at, width: t.width, size: t.size, angle: t.angle, ..Text::default() }.bounds();
    }
    [t.at[0] - 3.0, t.at[1] - t.width, t.at[0] + 3.0, t.at[1] + t.width]
}

fn from_rect(p: Point, r: Rect) -> f64 {
    (r[0] - p[0]).max(0.0).max(p[0] - r[2]).hypot((r[1] - p[1]).max(0.0).max(p[1] - r[3]))
}

/// A label of several lines: structure, name, `/` and place each a text of its own. Valid only with
/// exactly one name and a `/` or a single place.
fn block(p: Point, lines: &[Line], tip: Point) -> Option<Label> {
    let parts: Vec<(&Line, Part, String, Rect)> = lines.iter().filter(|t| from_text(p, t) <= BLOCK_RADIUS).filter_map(|t| part(&t.text).map(|(k, s)| (t, k, s, frame(t)))).collect();
    let away = |r: Rect| from_rect(p, r).min(from_rect(tip, r));
    let first = (0..parts.len()).min_by(|a, b| away(parts[*a].3).total_cmp(&away(parts[*b].3)))?;
    if away(parts[first].3) > BLOCK_START {
        return None;
    }
    let touch = |a: Rect, b: Rect| a[0] - BLOCK_EDGE <= b[2] && b[0] - BLOCK_EDGE <= a[2] && a[1] - BLOCK_EDGE <= b[3] && b[1] - BLOCK_EDGE <= a[3];
    let (mut ids, mut open) = (BTreeSet::from([first]), vec![first]);
    while let Some(i) = open.pop() {
        for j in 0..parts.len() {
            if touch(parts[i].3, parts[j].3) && ids.insert(j) {
                open.push(j);
            }
        }
    }
    let mut by: BTreeMap<Part, &str> = BTreeMap::new();
    for &i in &ids {
        if by.insert(parts[i].1, &parts[i].2).is_some() {
            return None;
        }
    }
    let name = *by.get(&Part::Name)?;
    if !by.contains_key(&Part::Target) && !by.contains_key(&Part::Slash) {
        return None;
    }
    let name = match by.get(&Part::Structure) {
        Some(s) if name.starts_with('-') => format!("{s}{name}"),
        _ => name.to_string(),
    };
    let texts = ids.iter().flat_map(|i| parts[*i].0.ids.iter().copied()).collect();
    Some(Label { target: by.get(&Part::Target).map(|s| s.to_string()).unwrap_or_default(), name: Some(name), ids: texts })
}

#[cfg(test)]
mod tests;
