//! The drawing of a page in an export archive (`.epdz`): groups, lines, circles, texts and pictures.
//!
//! The outer group `transformation` only turns y round (page in mm, y upwards): everything here is in the coordinates
//! inside it. Each function is a group `Id<class>_<number>` whose title is its full device tag and whose drawing already
//! stands turned and placed on the page. Connections are open lines outside all groups. Frame and title block are in the
//! group described as `Frame`. An interruption point names the one it leads to in its link.

use openecraft_core::xml::{self, Element};
use std::collections::HashMap;

pub type Point = [f64; 2];

#[derive(Clone, Debug, PartialEq)]
pub struct Style {
    pub width: f64,
    /// Name of the line type, `None` for a solid line.
    pub dash: Option<&'static str>,
    pub colour: Option<[u8; 3]>,
    pub filled: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub points: Vec<Point>,
    pub closed: bool,
    pub style: Style,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Circle {
    pub centre: Point,
    pub radius: f64,
    pub style: Style,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Text {
    pub text: String,
    pub at: Point,
    /// Of the base line on the page, in degrees.
    pub angle: f64,
    pub height: f64,
    pub h_anchor: &'static str,
    pub v_anchor: &'static str,
    pub colour: Option<[u8; 3]>,
    pub bold: bool,
    pub italic: bool,
    pub underlined: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub link: String,
    pub min: Point,
    pub max: Point,
    pub turned: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drawing {
    pub lines: Vec<Line>,
    pub circles: Vec<Circle>,
    pub texts: Vec<Text>,
    pub pictures: Vec<Picture>,
}

/// Class and number of an object.
pub type Id = (u32, u64);

#[derive(Clone, Debug, Default)]
pub struct Group {
    pub id: Id,
    pub title: String,
    /// The group it stands in, by its index.
    pub parent: Option<usize>,
    pub in_frame: bool,
    pub drawing: Drawing,
    /// The interruption point it leads to.
    pub target: Option<Id>,
}

impl Group {
    pub fn points(&self) -> impl Iterator<Item = Point> + '_ {
        let d = &self.drawing;
        let circles = d.circles.iter().flat_map(|c| [-c.radius, c.radius].map(|r| [c.centre[0] + r, c.centre[1] + r]));
        d.lines.iter().flat_map(|l| l.points.iter().copied()).chain(circles).chain(d.texts.iter().map(|t| t.at))
    }
}

#[derive(Clone, Debug, Default)]
pub struct Sheet {
    pub width: f64,
    pub height: f64,
    pub title: String,
    pub groups: Vec<Group>,
    /// What stands outside all groups.
    pub free: Drawing,
    pub frame: Drawing,
    /// Elements that could not be read.
    pub unreadable: usize,
}

/// Height of the characters per height of the font as EPLAN states it (Tahoma: a line is 1.5 heights).
const EM: f64 = 1.242;

/// `x' = a x + c y + e`, `y' = b x + d y + f`.
type Matrix = [f64; 6];
const UNIT: Matrix = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

fn product([a, b, c, d, e, f]: Matrix, n: Matrix) -> Matrix {
    [a * n[0] + c * n[1], b * n[0] + d * n[1], a * n[2] + c * n[3], b * n[2] + d * n[3], a * n[4] + c * n[5] + e, b * n[4] + d * n[5] + f]
}

fn moved(m: Matrix, [x, y]: Point) -> Point {
    [m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]]
}

fn scale(m: Matrix) -> f64 {
    (m[0] * m[3] - m[1] * m[2]).abs().sqrt()
}

/// The numbers of a list, `None` if one of them is none.
fn numbers(s: &str) -> Option<Vec<f64>> {
    s.split(|c: char| c == ',' || c.is_whitespace()).filter(|s| !s.is_empty()).map(|s| s.parse().ok()).collect()
}

fn matrix(transform: &str) -> Matrix {
    let mut m = UNIT;
    for step in transform.split(')') {
        let Some((name, values)) = step.split_once('(') else { continue };
        let Some(v) = numbers(values) else { continue };
        let shift = |x, y| [1.0, 0.0, 0.0, 1.0, x, y];
        let n = match (name.trim_matches(|c: char| c == ',' || c.is_whitespace()), &v[..]) {
            ("matrix", &[a, b, c, d, e, f]) => [a, b, c, d, e, f],
            ("translate", &[x, ref rest @ ..]) => shift(x, rest.first().copied().unwrap_or(0.0)),
            ("scale", &[x, ref rest @ ..]) => [x, 0.0, 0.0, rest.first().copied().unwrap_or(x), 0.0, 0.0],
            ("rotate", &[angle, ref rest @ ..]) => {
                let (s, c) = angle.to_radians().sin_cos();
                let turn = [c, s, -s, c, 0.0, 0.0];
                match *rest {
                    [x, y] => product(product(shift(x, y), turn), shift(-x, -y)),
                    _ => turn,
                }
            }
            _ => continue,
        };
        m = product(m, n);
    }
    m
}

/// The points of an arc after its start (SVG 1.1, F.6.5).
fn arc(from: Point, [rx, ry]: [f64; 2], turn: f64, large: bool, sweep: bool, to: Point) -> Vec<Point> {
    if rx == 0.0 || ry == 0.0 || from == to {
        return vec![to];
    }
    let (s, c) = turn.to_radians().sin_cos();
    let (dx, dy) = ((from[0] - to[0]) / 2.0, (from[1] - to[1]) / 2.0);
    let (x, y) = (c * dx + s * dy, -s * dx + c * dy);
    let (mut rx, mut ry) = (rx.abs(), ry.abs());
    let grow = (x * x / (rx * rx) + y * y / (ry * ry)).sqrt();
    if grow > 1.0 {
        (rx, ry) = (rx * grow, ry * grow);
    }
    let off = rx * rx * y * y + ry * ry * x * x;
    let mut k = if off > 0.0 { ((rx * rx * ry * ry - off) / off).max(0.0).sqrt() } else { 0.0 };
    if large == sweep {
        k = -k;
    }
    let (px, py) = (k * rx * y / ry, -k * ry * x / rx);
    let (cx, cy) = (c * px - s * py + (from[0] + to[0]) / 2.0, s * px + c * py + (from[1] + to[1]) / 2.0);
    let angle = |ux: f64, uy: f64, vx: f64, vy: f64| (ux * vy - uy * vx).atan2(ux * vx + uy * vy);
    let start = angle(1.0, 0.0, (x - px) / rx, (y - py) / ry);
    let mut way = angle((x - px) / rx, (y - py) / ry, (-x - px) / rx, (-y - py) / ry);
    if !sweep && way > 0.0 {
        way -= std::f64::consts::TAU;
    } else if sweep && way < 0.0 {
        way += std::f64::consts::TAU;
    }
    let n = ((way.abs() / (std::f64::consts::PI / 24.0)) as usize + 1).max(4);
    let mut out: Vec<Point> = (1..n)
        .map(|i| {
            let (s1, c1) = (start + way * i as f64 / n as f64).sin_cos();
            [cx + rx * c1 * c - ry * s1 * s, cy + rx * c1 * s + ry * s1 * c]
        })
        .collect();
    out.push(to);
    out
}

/// Commands and numbers of a path.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Token {
    Command(u8),
    Number(f64),
}

fn tokens(d: &str) -> Vec<Token> {
    let b = d.as_bytes();
    let digits = |mut i: usize| {
        while b.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
        i
    };
    let (mut out, mut i) = (Vec::new(), 0);
    while i < b.len() {
        if b"MLHVAZmlhvaz".contains(&b[i]) {
            out.push(Token::Command(b[i]));
            i += 1;
            continue;
        }
        let start = i + usize::from(b[i] == b'-');
        let mut end = digits(start);
        if b.get(end) == Some(&b'.') && digits(end + 1) > end + 1 {
            end = digits(end + 1);
        }
        if end == start {
            i += 1;
            continue;
        }
        if matches!(b.get(end), Some(b'e' | b'E')) {
            let sign = end + 1 + usize::from(matches!(b.get(end + 1), Some(b'+' | b'-')));
            if digits(sign) > sign {
                end = digits(sign);
            }
        }
        if let Ok(v) = d[i..end].parse() {
            out.push(Token::Number(v));
        }
        i = end;
    }
    out
}

/// The strokes of a path (M, L, H, V, A and Z) and whether each is closed; of a broken one what comes before the break.
fn path(d: &str) -> Vec<(Vec<Point>, bool)> {
    let tokens = tokens(d);
    let mut strokes: Vec<(Vec<Point>, bool)> = Vec::new();
    let (mut at, mut command, mut i) = (None::<Point>, None, 0);
    // The next numbers, if there are as many before the next command.
    let take = |i: &mut usize, n: usize| -> Option<Vec<f64>> {
        let v = tokens.get(*i..*i + n)?.iter().map(|t| if let Token::Number(v) = t { Some(*v) } else { None }).collect();
        *i += n;
        v
    };
    while i < tokens.len() {
        if let Token::Command(c) = tokens[i] {
            command = Some(c);
            i += 1;
            if c.eq_ignore_ascii_case(&b'z') {
                if let Some((points, closed)) = strokes.last_mut() {
                    if points.last() != points.first() {
                        points.push(points[0]);
                    }
                    *closed = true;
                    at = Some(points[0]);
                }
                continue;
            }
        }
        let Some(c) = command else { break };
        if at.is_none() && !c.eq_ignore_ascii_case(&b'm') {
            break;
        }
        let here = at.unwrap_or_default();
        let from = if c.is_ascii_lowercase() { here } else { [0.0; 2] };
        let added = match c.to_ascii_uppercase() {
            b'M' => {
                let Some(v) = take(&mut i, 2) else { break };
                strokes.push((Vec::new(), false));
                command = Some(if c == b'm' { b'l' } else { b'L' });
                vec![[v[0] + from[0], v[1] + from[1]]]
            }
            b'L' => match take(&mut i, 2) {
                Some(v) => vec![[v[0] + from[0], v[1] + from[1]]],
                None => break,
            },
            b'H' => match take(&mut i, 1) {
                Some(v) => vec![[v[0] + from[0], here[1]]],
                None => break,
            },
            b'V' => match take(&mut i, 1) {
                Some(v) => vec![[here[0], v[0] + from[1]]],
                None => break,
            },
            b'A' => match take(&mut i, 7) {
                Some(v) => arc(here, [v[0], v[1]], v[2], v[3] != 0.0, v[4] != 0.0, [v[5] + from[0], v[6] + from[1]]),
                None => break,
            },
            // Numbers after the end of a stroke.
            _ => {
                i += 1;
                continue;
            }
        };
        at = added.last().copied();
        if let Some(stroke) = strokes.last_mut() {
            stroke.0.extend(added);
        }
    }
    strokes.retain(|s| s.0.len() >= 2);
    strokes
}

pub fn colour(s: &str) -> Option<[u8; 3]> {
    let s = s.trim().to_lowercase();
    if let Some(v) = s.strip_prefix("rgb(").and_then(|s| s.strip_suffix(')')) {
        let v: Vec<u8> = v.split(',').map(|v| v.trim().parse::<u32>().ok().map(|v| v.min(255) as u8)).collect::<Option<_>>()?;
        return v.try_into().ok();
    }
    let hex: Vec<u8> = s.strip_prefix('#')?.chars().map(|c| c.to_digit(16).map(|d| d as u8)).collect::<Option<_>>()?;
    match hex[..] {
        [r, g, b] => Some([r * 17, g * 17, b * 17]),
        [a, b, c, d, e, f] => Some([a * 16 + b, c * 16 + d, e * 16 + f]),
        _ => None,
    }
}

fn dash(pattern: &str) -> Option<&'static str> {
    let Some(mut v) = numbers(pattern) else { return Some("Dashed") };
    if v.iter().all(|&v| v == 0.0) {
        return None;
    }
    if v.len() % 2 == 1 {
        v.extend(v.clone());
    }
    let dashes: Vec<f64> = v.into_iter().step_by(2).collect();
    let longest = dashes.iter().copied().fold(0.0, f64::max);
    Some(match dashes.iter().filter(|&&d| d < longest / 2.0).count() {
        0 => "Dashed",
        1 => "DashDotted",
        _ => "DashDotDotted",
    })
}

type Css = HashMap<String, HashMap<String, String>>;

fn css(root: &Element) -> Css {
    let mut out = Css::new();
    for style in root.descendants("style") {
        for rule in style.text.split('}') {
            let Some((names, values)) = rule.split_once('{') else { continue };
            let Some((_, name)) = names.trim().rsplit_once('.') else { continue };
            let values = values.split(';').filter_map(|v| v.split_once(':')).map(|(k, v)| (k.trim().to_string(), v.trim().to_string()));
            out.insert(name.to_string(), values.collect());
        }
    }
    out
}

/// `Id17_4711`.
fn id(s: &str) -> Option<Id> {
    let (class, number) = s.strip_prefix("Id")?.split_once('_')?;
    Some((class.parse().ok()?, number.parse().ok()?))
}

fn whole_text(e: &Element) -> String {
    e.children.iter().fold(e.text.clone(), |s, c| s + &whole_text(c))
}

struct Reader {
    css: Css,
    sheet: Sheet,
}

/// Where the elements being read belong.
#[derive(Clone, Copy)]
struct Place {
    group: Option<usize>,
    in_frame: bool,
    matrix: Matrix,
}

impl Reader {
    /// A property of the class of an element, else its own.
    fn property<'a>(&'a self, e: &'a Element, name: &str) -> Option<&'a str> {
        self.css.get(e.attr("class").unwrap_or_default()).and_then(|c| c.get(name)).map(String::as_str).or_else(|| e.attr(name))
    }

    fn style(&self, e: &Element, m: Matrix) -> Style {
        let width = self.property(e, "stroke-width").unwrap_or("0.25").parse::<f64>().map_or(0.25, |w| w * scale(m));
        let dash = self.property(e, "stroke-dasharray").filter(|d| !matches!(*d, "none" | "")).and_then(dash);
        let filled = self.property(e, "fill").is_some_and(|f| !matches!(f, "none" | ""));
        Style { width, dash, colour: self.property(e, "stroke").and_then(colour), filled }
    }

    fn drawing(&mut self, p: Place) -> &mut Drawing {
        match p.group {
            Some(g) => &mut self.sheet.groups[g].drawing,
            None if p.in_frame => &mut self.sheet.frame,
            None => &mut self.sheet.free,
        }
    }

    fn walk(&mut self, e: &Element, p: Place) {
        for c in &e.children {
            let number = |name: &str| c.attr(name).map_or(Some(0.0), |v| v.trim().parse::<f64>().ok());
            match c.name.as_str() {
                "g" => {
                    let ident = c.attr("id").unwrap_or_default();
                    let in_frame = p.in_frame || c.child("desc").is_some_and(|d| d.text.trim() == "Frame");
                    let transform = c.attr("transform").filter(|_| ident != "transformation");
                    let mut inner = Place { in_frame, matrix: transform.map_or(p.matrix, |t| product(p.matrix, matrix(t))), ..p };
                    if let Some(id) = id(ident) {
                        let title = c.child("title").map(|t| t.text.trim().to_string()).unwrap_or_default();
                        self.sheet.groups.push(Group { id, title, parent: p.group, in_frame, ..Default::default() });
                        inner.group = Some(self.sheet.groups.len() - 1);
                    }
                    self.walk(c, inner);
                }
                "a" => {
                    if let Some(g) = p.group.map(|g| &mut self.sheet.groups[g]).filter(|g| g.target.is_none()) {
                        let mut ids = c.attr("href").unwrap_or_default().split('\'').skip(1).step_by(2).filter_map(id);
                        if ids.next() == Some(g.id) {
                            g.target = ids.next();
                        }
                    }
                    self.walk(c, p);
                }
                "path" | "line" | "polyline" | "polygon" | "rect" => {
                    let Some(strokes) = strokes(c, number) else {
                        self.sheet.unreadable += 1;
                        continue;
                    };
                    let style = self.style(c, p.matrix);
                    let lines = strokes.into_iter().map(|(points, closed)| Line { points: points.into_iter().map(|q| moved(p.matrix, q)).collect(), closed, style: style.clone() });
                    self.drawing(p).lines.extend(lines);
                }
                "circle" | "ellipse" => {
                    let radius = c.attr("r").or(c.attr("rx")).and_then(|r| r.trim().parse::<f64>().ok());
                    let (Some(x), Some(y), Some(r)) = (number("cx"), number("cy"), radius) else {
                        self.sheet.unreadable += 1;
                        continue;
                    };
                    let circle = Circle { centre: moved(p.matrix, [x, y]), radius: r * scale(p.matrix), style: self.style(c, p.matrix) };
                    self.drawing(p).circles.push(circle);
                }
                "text" => {
                    let text = whole_text(c);
                    if !text.trim().is_empty() {
                        let text = self.text(c, text, p.matrix, [number("x"), number("y")].map(Option::unwrap_or_default));
                        self.drawing(p).texts.push(text);
                    }
                }
                "image" => {
                    let [Some(x), Some(y), Some(w), Some(h)] = ["x", "y", "width", "height"].map(number) else {
                        self.sheet.unreadable += 1;
                        continue;
                    };
                    let (a, b) = (moved(p.matrix, [x, y]), moved(p.matrix, [x + w, y + h]));
                    let picture = Picture {
                        link: c.attr("href").unwrap_or_default().into(),
                        min: [a[0].min(b[0]), a[1].min(b[1])],
                        max: [a[0].max(b[0]), a[1].max(b[1])],
                        turned: p.matrix[1].abs() > 1e-9 || p.matrix[2].abs() > 1e-9,
                    };
                    self.drawing(Place { group: None, ..p }).pictures.push(picture);
                }
                "desc" | "title" | "defs" | "style" | "script" | "metadata" => {}
                _ => self.walk(c, p),
            }
        }
    }

    fn text(&self, e: &Element, text: String, outer: Matrix, [x, y]: [f64; 2]) -> Text {
        let m = e.attr("transform").map_or(outer, |t| product(outer, matrix(t)));
        let m = product(m, [1.0, 0.0, 0.0, 1.0, x, y]);
        let size = self.property(e, "font-size").and_then(|s| s.trim_end_matches("px").parse::<f64>().ok()).unwrap_or(1.8 * EM);
        let weight = self.property(e, "font-weight").unwrap_or_default().to_lowercase();
        Text {
            text,
            at: moved(m, [0.0; 2]),
            // The text itself stands upright with its own scale(1, -1).
            angle: (m[1].atan2(m[0]).to_degrees() * 1000.0).round() / 1000.0,
            height: (size * scale(m) / EM * 20.0).round() / 20.0,
            h_anchor: match self.property(e, "text-anchor") {
                Some("middle") => "Center",
                Some("end") => "Right",
                _ => "Left",
            },
            v_anchor: match self.property(e, "dominant-baseline") {
                Some("central" | "middle") => "Middle",
                Some("text-after-edge" | "alphabetic" | "auto") => "Bottom",
                _ => "Top",
            },
            colour: self.property(e, "fill").and_then(colour),
            bold: matches!(weight.as_str(), "bold" | "bolder") || weight.parse::<u32>().is_ok_and(|w| w >= 600),
            italic: matches!(self.property(e, "font-style"), Some("italic" | "oblique")),
            underlined: self.property(e, "text-decoration").is_some_and(|d| d.contains("underline")),
        }
    }
}

/// The strokes of an element, `None` if its numbers cannot be read.
fn strokes(e: &Element, number: impl Fn(&str) -> Option<f64>) -> Option<Vec<(Vec<Point>, bool)>> {
    Some(match e.name.as_str() {
        "path" => path(e.attr("d").unwrap_or_default()),
        "line" => vec![(vec![[number("x1")?, number("y1")?], [number("x2")?, number("y2")?]], false)],
        "rect" => {
            let (x, y, w, h) = (number("x")?, number("y")?, number("width")?, number("height")?);
            vec![(vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h], [x, y]], true)]
        }
        name => {
            let closed = name == "polygon";
            let mut points: Vec<Point> = numbers(e.attr("points").unwrap_or_default())?.chunks_exact(2).map(|p| [p[0], p[1]]).collect();
            points.extend(points.first().copied().filter(|_| closed));
            Some((points, closed)).filter(|s| s.0.len() >= 2).into_iter().collect()
        }
    })
}

pub fn read(data: &[u8]) -> Result<Sheet, String> {
    let root = xml::parse(String::from_utf8_lossy(data).trim_start_matches('\u{FEFF}'))?;
    let size = root.attr("viewBox").and_then(numbers).filter(|v| v.len() == 4).map_or([420.0, 297.0], |v| [v[2], v[3]]);
    let title = root.child("title").map(|t| t.text.trim().to_string()).unwrap_or_default();
    let mut reader = Reader { css: css(&root), sheet: Sheet { width: size[0], height: size[1], title, ..Default::default() } };
    reader.walk(&root, Place { group: None, in_frame: false, matrix: UNIT });
    Ok(reader.sheet)
}

#[cfg(test)]
mod tests;
