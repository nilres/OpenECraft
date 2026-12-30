//! Reads the drawing commands of a page: paths with lines, arcs and circles, texts put together from
//! their letters, and pictures.

use crate::color::Space;
use crate::font::Font;
use crate::page::{dist, round_to, Note, NoteKind, Page, Path, Picture, Point, Rect, Rgb, Segment, Stroke, Text};
use crate::picture;
use openecraft_scan::pdf::{Dict, File, Lexer, Obj};
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

const MAX_OPERATORS: usize = 10_000_000;
const MAX_PATHS: usize = 2_000_000;
const MAX_DEPTH: usize = 24;

pub type Matrix = [f64; 6];
const IDENTITY: Matrix = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

/// First `a`, then `b`.
fn mul(a: &Matrix, b: &Matrix) -> Matrix {
    [a[0] * b[0] + a[1] * b[2], a[0] * b[1] + a[1] * b[3], a[2] * b[0] + a[3] * b[2], a[2] * b[1] + a[3] * b[3], a[4] * b[0] + a[5] * b[2] + b[4], a[4] * b[1] + a[5] * b[3] + b[5]]
}

pub fn apply(m: &Matrix, x: f64, y: f64) -> Point {
    [x * m[0] + y * m[2] + m[4], x * m[1] + y * m[3] + m[5]]
}

fn r4(v: f64) -> f64 {
    round_to(v, 4)
}

fn r4p(p: Point) -> Point {
    [r4(p[0]), r4(p[1])]
}

type Operators = Vec<(Vec<u8>, Vec<Obj>)>;

/// The commands of a content stream with their operands; a picture in the stream is one command `BI`.
fn operators(data: &[u8]) -> Operators {
    let mut lx = Lexer::new(data, 0);
    let (mut out, mut args) = (Operators::new(), Vec::new());
    loop {
        if let Some(o) = lx.obj(0) {
            args.push(o);
            if args.len() > 100_000 {
                args.clear();
            }
            continue;
        }
        lx.skip();
        let op = lx.word().to_vec();
        if op.is_empty() {
            if lx.peek().is_none() {
                return out;
            }
            lx.at += 1;
            continue;
        }
        if op == b"BI" {
            let mut d = Dict::new();
            while let Some(Obj::Name(k)) = lx.obj(0) {
                let long = match k.as_str() {
                    "W" => "Width",
                    "H" => "Height",
                    "BPC" => "BitsPerComponent",
                    "CS" => "ColorSpace",
                    "F" => "Filter",
                    "DP" => "DecodeParms",
                    "IM" => "ImageMask",
                    "D" => "Decode",
                    k => k,
                };
                d.insert(long.to_string(), lx.obj(0).unwrap_or(Obj::Null));
            }
            lx.skip();
            lx.word();
            let start = (lx.at + 1).min(data.len());
            let blank = |k: usize| data.get(k).is_none_or(|b| matches!(b, b' ' | b'\t' | b'\r' | b'\n' | b'\x0c' | 0));
            let end = (start..data.len()).find(|&k| blank(k) && data[k + 1..].starts_with(b"EI") && blank(k + 3)).unwrap_or(data.len());
            out.push((op, vec![Obj::Stream(d, data[start..end].to_vec())]));
            lx.at = (end + 3).min(data.len());
        } else {
            out.push((op, std::mem::take(&mut args)));
        }
        args.clear();
    }
}

#[derive(Clone)]
struct State {
    m: Matrix,
    width: f64,
    dash: Vec<f64>,
    stroke_space: Option<Space>,
    fill_space: Option<Space>,
    stroke: Rgb,
    fill: Rgb,
    stroke_cover: f64,
    fill_cover: f64,
    font: Option<Rc<Font>>,
    size: f64,
    letter_gap: f64,
    word_gap: f64,
    stretch: f64,
    leading: f64,
    rise: f64,
    mode: i64,
    clip: Rect,
}

/// A text being put together from its letters.
struct Run {
    /// Each piece of text, where it starts and where it ends.
    letters: Vec<(String, Point, Point)>,
    /// The way it runs, of length 1.
    dir: Point,
    font: Rc<Font>,
    size: f64,
    angle: f64,
    color: Rgb,
    sure: bool,
    hidden: bool,
    group: String,
    z: usize,
}

/// What the pages of a file share.
pub struct Shared<'a> {
    pub file: &'a File,
    /// Layers switched off, by their object number.
    pub hidden: Vec<u32>,
    pub fonts: HashMap<u32, Rc<Font>>,
    forms: HashMap<u32, Rc<Operators>>,
}

impl<'a> Shared<'a> {
    pub fn new(file: &'a File, hidden: Vec<u32>) -> Self {
        Shared { file, hidden, fonts: HashMap::new(), forms: HashMap::new() }
    }
}

pub struct Reader<'a, 's> {
    shared: &'s mut Shared<'a>,
    pub page: Page,
    z: usize,
    ops: usize,
    notes: BTreeMap<(NoteKind, String), usize>,
    run: Option<Run>,
    /// Forms being drawn, to notice circles.
    stack: Vec<u32>,
    group: String,
    instances: usize,
    /// Marked content around the current command: whether it shows and its layer.
    layers: Vec<(bool, String)>,
}

/// The path being built; `None` between its parts.
#[derive(Default)]
struct Pen {
    path: Vec<Option<Segment>>,
    at: Option<Point>,
    start: Option<Point>,
}

impl Pen {
    fn close(&mut self) {
        if let (Some(a), Some(b)) = (self.at, self.start) {
            if a != b {
                self.path.push(Some(Segment::Line(a, b)));
            }
        }
    }

    /// Its segments; filled parts are closed.
    fn finish(self, filled: bool) -> Vec<Segment> {
        let mut out = Vec::new();
        for part in self.path.split(Option::is_none) {
            let part: Vec<Segment> = part.iter().flatten().cloned().collect();
            let ends = part.first().and_then(Segment::ends).zip(part.last().and_then(Segment::ends));
            out.extend(part);
            if let Some(((a, _), (_, b))) = ends.filter(|((a, _), (_, b))| filled && dist(*a, *b) > 1e-9) {
                out.push(Segment::Line(b, a));
            }
        }
        out
    }
}

fn nums(args: &[Obj]) -> Vec<f64> {
    args.iter().filter_map(Obj::num).collect()
}

fn intersect(a: Rect, b: Rect) -> Rect {
    [a[0].max(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].min(b[3])]
}

impl<'a, 's> Reader<'a, 's> {
    /// Reads the page with its content; `base` leads from the page's units to millimetres on the sheet.
    pub fn read(shared: &'s mut Shared<'a>, page: Page, content: &[u8], resources: &Dict, base: Matrix) -> (Page, Vec<Note>) {
        let frame = [0.0, 0.0, page.width, page.height];
        let mut r = Reader { shared, page, z: 0, ops: 0, notes: BTreeMap::new(), run: None, stack: Vec::new(), group: String::new(), instances: 0, layers: Vec::new() };
        let state = State {
            m: base,
            width: 1.0,
            dash: Vec::new(),
            stroke_space: None,
            fill_space: None,
            stroke: [0; 3],
            fill: [0; 3],
            stroke_cover: 1.0,
            fill_cover: 1.0,
            font: None,
            size: 0.0,
            letter_gap: 0.0,
            word_gap: 0.0,
            stretch: 1.0,
            leading: 0.0,
            rise: 0.0,
            mode: 0,
            clip: frame,
        };
        if r.draw(&operators(content), resources, state, 0).is_none() {
            r.note(NoteKind::Missing, "The page has too many drawing commands; the rest of it is left out");
        }
        r.finish_run();
        let area: f64 = r.page.pictures.iter().map(|p| (p.bounds[2] - p.bounds[0]) * (p.bounds[3] - p.bounds[1])).sum();
        r.page.scan = !r.page.pictures.is_empty() && area >= 0.7 * r.page.width * r.page.height && r.page.paths.len() < 20 && r.page.texts.iter().all(|t| t.hidden);
        let notes = r.notes.into_iter().map(|((kind, text), count)| Note { kind, text, page: None, count }).collect();
        (r.page, notes)
    }

    fn note(&mut self, kind: NoteKind, text: impl Into<String>) {
        *self.notes.entry((kind, text.into())).or_default() += 1;
    }

    fn visible(&self) -> bool {
        self.layers.iter().all(|(shown, _)| *shown)
    }

    fn group(&self) -> String {
        if self.group.is_empty() {
            self.layers.iter().rev().find(|(_, l)| !l.is_empty()).map(|(_, l)| format!("oc:{l}")).unwrap_or_default()
        } else {
            self.group.clone()
        }
    }

    /// Draws a stream of commands; `None` when there are too many.
    fn draw(&mut self, ops: &Operators, res: &Dict, mut s: State, depth: usize) -> Option<()> {
        let file = self.shared.file;
        let sub = |k: &str| file.key(res, k).dict();
        let mut saved: Vec<State> = Vec::new();
        let mut pen = Pen::default();
        let mut clipping = false;
        let (mut tm, mut line) = (IDENTITY, IDENTITY);
        for (op, args) in ops {
            self.ops += 1;
            if self.ops > MAX_OPERATORS || self.page.paths.len() > MAX_PATHS {
                return None;
            }
            let v = nums(args);
            let need = match op.as_slice() {
                b"c" | b"cm" | b"Tm" => 6,
                b"v" | b"y" | b"re" => 4,
                b"l" | b"m" | b"Td" | b"TD" => 2,
                b"w" | b"Tc" | b"Tw" | b"Tz" | b"TL" | b"Ts" | b"Tr" | b"Tf" => 1,
                _ => 0,
            };
            if v.len() < need {
                self.note(NoteKind::Different, format!("Commands without valid operands are left out: {}", String::from_utf8_lossy(op)));
                continue;
            }
            let at = |s: &State, k: usize| apply(&s.m, v[k], v[k + 1]);
            match op.as_slice() {
                b"m" => {
                    pen.at = Some(at(&s, 0));
                    pen.start = pen.at;
                    pen.path.push(None);
                }
                b"l" => {
                    let p = at(&s, 0);
                    match pen.at {
                        Some(a) => pen.path.push(Some(Segment::Line(a, p))),
                        None => pen.start = Some(p),
                    }
                    pen.at = Some(p);
                }
                b"c" | b"v" | b"y" => {
                    let (p1, p2, p3) = match op.as_slice() {
                        b"c" => (Some(at(&s, 0)), at(&s, 2), at(&s, 4)),
                        b"v" => (pen.at, at(&s, 0), at(&s, 2)),
                        _ => (Some(at(&s, 0)), at(&s, 2), at(&s, 2)),
                    };
                    if let Some((a, p1)) = pen.at.zip(p1) {
                        pen.path.push(Some(Segment::Bezier([a, p1, p2, p3])));
                    }
                    pen.at = Some(p3);
                }
                b"re" => {
                    let (x, y, w, h) = (v[0], v[1], v[2], v[3]);
                    let c = [apply(&s.m, x, y), apply(&s.m, x + w, y), apply(&s.m, x + w, y + h), apply(&s.m, x, y + h)];
                    pen.path.push(None);
                    if (s.m[1].abs() < 1e-9 && s.m[2].abs() < 1e-9) || (s.m[0].abs() < 1e-9 && s.m[3].abs() < 1e-9) {
                        let b = Segment::Line(c[0], c[2]).bounds();
                        pen.path.push(Some(Segment::Rect([b[0], b[1]], [b[2], b[3]])));
                    } else {
                        pen.path.extend((0..4).map(|k| Some(Segment::Line(c[k], c[(k + 1) % 4]))));
                    }
                    pen.path.push(None);
                    pen.at = Some(c[0]);
                    pen.start = pen.at;
                }
                b"h" => {
                    pen.close();
                    pen.at = pen.start;
                }
                b"S" | b"s" | b"f" | b"F" | b"f*" | b"B" | b"B*" | b"b" | b"b*" | b"n" => {
                    let mut pen = std::mem::take(&mut pen);
                    if matches!(op[0], b's' | b'b') {
                        pen.close();
                    }
                    let (stroke, fill) = (matches!(op[0], b'S' | b's' | b'B' | b'b'), matches!(op[0], b'f' | b'F' | b'B' | b'b'));
                    let segments = pen.finish(fill);
                    let extent = segments.iter().map(Segment::bounds).reduce(crate::page::union);
                    if stroke || fill {
                        self.path(segments, &s, stroke, fill);
                    }
                    if std::mem::take(&mut clipping) {
                        if let Some(b) = extent {
                            s.clip = intersect(s.clip, b);
                        }
                    }
                }
                b"W" | b"W*" => clipping = true,
                b"q" => saved.push(s.clone()),
                b"Q" => {
                    if let Some(old) = saved.pop() {
                        s = old;
                    }
                }
                b"cm" => s.m = mul(&[v[0], v[1], v[2], v[3], v[4], v[5]], &s.m),
                b"w" => s.width = v[0],
                b"d" => {
                    if let Some(Obj::Array(a)) = args.first() {
                        s.dash = nums(a);
                    }
                }
                b"gs" => {
                    let Some(g) = args.first().and_then(Obj::name).and_then(|n| sub("ExtGState").and_then(|d| file.key(d, n).dict())) else { continue };
                    if let Some(w) = file.num(g, "LW") {
                        s.width = w;
                    }
                    if let Obj::Array(d) = file.key(g, "D") {
                        if let Some(Obj::Array(a)) = d.first().map(|a| file.get(a)) {
                            s.dash = a.iter().filter_map(|v| file.get(v).num()).collect();
                        }
                    }
                    s.stroke_cover = file.num(g, "CA").unwrap_or(s.stroke_cover);
                    s.fill_cover = file.num(g, "ca").unwrap_or(s.fill_cover);
                    if let Obj::Array(f) = file.key(g, "Font") {
                        if let (Some(font), Some(size)) = (f.first(), f.get(1).and_then(|v| file.get(v).num())) {
                            s.font = self.font(font);
                            s.size = size;
                        }
                    }
                }
                b"g" | b"rg" | b"k" | b"G" | b"RG" | b"K" => {
                    let c = match op.to_ascii_lowercase().as_slice() {
                        b"g" => Space::Gray,
                        b"rg" => Space::Rgb,
                        _ => Space::Cmyk,
                    }
                    .rgb(&v);
                    if op[0].is_ascii_lowercase() {
                        (s.fill_space, s.fill) = (None, c);
                    } else {
                        (s.stroke_space, s.stroke) = (None, c);
                    }
                }
                b"cs" | b"CS" => {
                    let space = args.first().map(|o| Space::read(file, o, sub("ColorSpace")));
                    if op == b"cs" {
                        (s.fill_space, s.fill) = (space, [0; 3]);
                    } else {
                        (s.stroke_space, s.stroke) = (space, [0; 3]);
                    }
                }
                b"sc" | b"scn" | b"SC" | b"SCN" => {
                    let filling = op[0] == b's';
                    let space = if filling { &s.fill_space } else { &s.stroke_space };
                    let c = match space {
                        // A pattern stays an area, in its own colour if the file gives one.
                        Some(Space::Pattern(Some(base))) if base.components() > 0 && v.len() >= base.components() => base.rgb(&v),
                        Some(Space::Pattern(_)) => [128; 3],
                        _ if matches!(args.last(), Some(Obj::Name(_))) => [128; 3],
                        Some(space) => space.rgb(&v),
                        None => match v.len() {
                            0 | 1 => Space::Gray,
                            2 | 3 => Space::Rgb,
                            _ => Space::Cmyk,
                        }
                        .rgb(&v),
                    };
                    if filling {
                        s.fill = c;
                    } else {
                        s.stroke = c;
                    }
                }
                b"BT" => (tm, line) = (IDENTITY, IDENTITY),
                b"Tf" => {
                    let font = args.first().and_then(Obj::name).and_then(|n| sub("Font").and_then(|d| d.get(n)));
                    s.font = font.and_then(|f| self.font(f));
                    s.size = v[0];
                }
                b"Td" | b"TD" => {
                    if op == b"TD" {
                        s.leading = -v[1];
                    }
                    line = mul(&[1.0, 0.0, 0.0, 1.0, v[0], v[1]], &line);
                    tm = line;
                }
                b"Tm" => {
                    line = [v[0], v[1], v[2], v[3], v[4], v[5]];
                    tm = line;
                }
                b"T*" | b"'" | b"\"" | b"Tj" | b"TJ" => {
                    if op == b"\"" && v.len() >= 2 {
                        (s.word_gap, s.letter_gap) = (v[0], v[1]);
                    }
                    if !matches!(op.as_slice(), b"Tj" | b"TJ") {
                        line = mul(&[1.0, 0.0, 0.0, 1.0, 0.0, -s.leading], &line);
                        tm = line;
                    }
                    match args.last() {
                        Some(Obj::Array(parts)) => tm = self.show(&s, tm, parts),
                        Some(o @ Obj::Str(_)) => tm = self.show(&s, tm, std::slice::from_ref(o)),
                        _ => {}
                    }
                }
                b"Tc" => s.letter_gap = v[0],
                b"Tw" => s.word_gap = v[0],
                b"Tz" => s.stretch = v[0] / 100.0,
                b"TL" => s.leading = v[0],
                b"Ts" => s.rise = v[0],
                b"Tr" => s.mode = v[0] as i64,
                b"Do" => {
                    let o = args.first().and_then(Obj::name).and_then(|n| sub("XObject").and_then(|d| d.get(n)).map(|o| (n, o)));
                    match o {
                        Some((name, o)) => self.object(name, o, res, &s, depth)?,
                        None => self.note(NoteKind::Missing, "Objects the page draws are not in the file"),
                    }
                }
                b"BI" => self.picture(&args[0], &s, sub("ColorSpace")),
                b"sh" => self.note(NoteKind::GraphicOnly, "Colour gradients are not taken over"),
                b"BDC" => {
                    let layer = (args.first().and_then(Obj::name) == Some("OC")).then(|| args.get(1)).flatten().and_then(|p| match p {
                        Obj::Name(n) => sub("Properties").and_then(|d| d.get(n)),
                        p => Some(p),
                    });
                    let shown = layer.map_or((true, String::new()), |l| self.layer(l));
                    self.layers.push(shown);
                }
                b"BMC" => self.layers.push((true, String::new())),
                b"EMC" => {
                    self.layers.pop();
                }
                _ => {}
            }
        }
        Some(())
    }

    /// Whether a layer shows, and its name.
    fn layer(&mut self, l: &Obj) -> (bool, String) {
        let file = self.shared.file;
        let Some(d) = file.get(l).dict() else { return (true, String::new()) };
        let (groups, name) = if file.key(d, "Type").name() == Some("OCG") {
            (vec![l], crate::document::text(file.key(d, "Name")))
        } else {
            match d.get("OCGs") {
                Some(o) => match file.get(o) {
                    Obj::Array(v) => (v.iter().collect(), String::new()),
                    _ => (vec![o], String::new()),
                },
                None => (Vec::new(), String::new()),
            }
        };
        let off = !groups.is_empty() && groups.iter().all(|g| matches!(g, Obj::Ref(n) if self.shared.hidden.contains(n)));
        if off {
            self.note(NoteKind::Info, format!("The content of a layer that is switched off is left out: {name}"));
        }
        (!off, name)
    }

    fn path(&mut self, segments: Vec<Segment>, s: &State, stroke: bool, fill: bool) {
        if !self.visible() || segments.is_empty() {
            return;
        }
        let mut p = Path { segments: arcs(segments), ..Path::default() };
        if stroke && s.stroke_cover > 0.0 {
            let k = (s.m[0] * s.m[3] - s.m[1] * s.m[2]).abs().sqrt();
            p.stroke = Some(Stroke { color: s.stroke, width: r4(s.width * k), dash: s.dash.iter().map(|v| r4(v * k)).collect() });
        }
        if fill && s.fill_cover > 0.0 {
            p.fill = Some(s.fill);
        }
        if p.stroke.is_none() && p.fill.is_none() {
            return self.note(NoteKind::Info, "Transparent paths are left out");
        }
        let (b, c) = (p.bounds().unwrap_or_default(), s.clip);
        if b[2] < c[0] - 0.01 || b[0] > c[2] + 0.01 || b[3] < c[1] - 0.01 || b[1] > c[3] + 0.01 {
            return self.note(NoteKind::Info, "Paths outside the visible area are left out");
        }
        for g in &mut p.segments {
            for q in g.points_mut() {
                *q = r4p(*q);
            }
        }
        p.group = self.group();
        p.z = self.z;
        self.z += 1;
        self.page.paths.push(p);
    }

    fn font(&mut self, o: &Obj) -> Option<Rc<Font>> {
        let number = if let Obj::Ref(n) = o { Some(*n) } else { None };
        if let Some(f) = number.and_then(|n| self.shared.fonts.get(&n)) {
            return Some(f.clone());
        }
        let file = self.shared.file;
        let mut notes = Vec::new();
        let font = Rc::new(Font::read(file, file.get(o).dict()?, &mut |n| notes.push(n)));
        for n in notes {
            self.note(NoteKind::Different, n);
        }
        if let Some(n) = number {
            self.shared.fonts.insert(n, font.clone());
        }
        Some(font)
    }

    fn show(&mut self, s: &State, mut tm: Matrix, parts: &[Obj]) -> Matrix {
        let Some(font) = s.font.clone() else {
            self.note(NoteKind::Different, "Texts without a font are left out");
            return tm;
        };
        for p in parts {
            match p {
                Obj::Num(v) => tm = mul(&[1.0, 0.0, 0.0, 1.0, -v / 1000.0 * s.size * s.stretch, 0.0], &tm),
                Obj::Str(b) => {
                    for (code, bytes) in font.codes(b) {
                        let shape = mul(&[s.size * s.stretch, 0.0, 0.0, s.size, 0.0, s.rise], &mul(&tm, &s.m));
                        let space = if bytes == 1 && code == 32 { s.word_gap } else { 0.0 };
                        tm = mul(&[1.0, 0.0, 0.0, 1.0, (font.advance(code) * s.size + s.letter_gap + space) * s.stretch, 0.0], &tm);
                        let end = apply(&mul(&tm, &s.m), 0.0, s.rise);
                        self.letter(s, &font, &shape, end, code);
                    }
                }
                _ => {}
            }
        }
        tm
    }

    fn letter(&mut self, s: &State, font: &Rc<Font>, m: &Matrix, end: Point, code: u32) {
        if !self.visible() {
            return;
        }
        let at = [m[4], m[5]];
        let size = m[2].hypot(m[3]);
        if size <= 1e-9 {
            return;
        }
        let hidden = matches!(s.mode, 3 | 7);
        if !hidden && !crate::page::holds(s.clip, at, 1.0) {
            return self.note(NoteKind::Info, "Characters outside the visible area are left out");
        }
        let (text, sure) = font.text(code);
        let angle = m[1].atan2(m[0]).to_degrees();
        let color = if matches!(s.mode, 1 | 5) { s.stroke } else { s.fill };
        let group = self.group();
        if let Some(r) = &mut self.run {
            let last = r.letters.last().map_or(at, |l| l.2);
            let v = [at[0] - last[0], at[1] - last[1]];
            let (along, across) = (v[0] * r.dir[0] + v[1] * r.dir[1], v[1] * r.dir[0] - v[0] * r.dir[1]);
            let same = Rc::ptr_eq(&r.font, font) && (r.size - size).abs() < 1e-3 && (r.angle - angle).abs() < 0.05 && r.color == color && r.hidden == hidden && r.group == group;
            if same && across.abs() <= 0.05 * size && (-0.15 * size..=0.3 * size).contains(&along) {
                if along > 0.15 * size && text != " " && r.letters.last().is_some_and(|l| l.0 != " ") {
                    r.letters.push((" ".to_string(), last, at));
                }
                r.letters.push((text, at, end));
                r.sure &= sure;
                return;
            }
        }
        self.finish_run();
        let length = m[0].hypot(m[1]);
        let dir = if length > 0.0 { [m[0] / length, m[1] / length] } else { [0.0; 2] };
        self.run = Some(Run { letters: vec![(text, at, end)], dir, font: font.clone(), size, angle, color, sure, hidden, group, z: self.z });
        self.z += 1;
    }

    fn finish_run(&mut self) {
        let Some(r) = self.run.take() else { return };
        let shown: Vec<_> = r.letters.iter().filter(|l| !l.0.trim().is_empty()).collect();
        let (Some(first), Some(last)) = (shown.first(), shown.last()) else { return };
        // Spaces around it do not belong to the text.
        let (at, end) = (first.1, last.2);
        let width = (end[0] - at[0]) * r.dir[0] + (end[1] - at[1]) * r.dir[1];
        let text = r.letters.iter().map(|l| l.0.as_str()).collect::<String>().trim().to_string();
        self.page.texts.push(Text { text, at: r4p(at), size: r4(r.size), width: r4(width.max(0.0)), angle: r4(r.angle), color: r.color, font: r.font.name.clone(), sure: r.sure, bold: r.font.bold, italic: r.font.italic, hidden: r.hidden, group: r.group, z: r.z });
    }

    /// Draws a named object: a picture or a form with commands of its own.
    fn object(&mut self, name: &str, o: &Obj, res: &Dict, s: &State, depth: usize) -> Option<()> {
        let file = self.shared.file;
        let form = file.get(o);
        let Some(d) = form.dict() else {
            self.note(NoteKind::Missing, "Objects the page draws are not in the file");
            return Some(());
        };
        match file.key(d, "Subtype").name() {
            Some("Image") => {
                self.picture(form, s, file.key(res, "ColorSpace").dict());
                return Some(());
            }
            Some("Form") => {}
            _ => return Some(()),
        }
        let number = if let Obj::Ref(n) = o { *n } else { 0 };
        if depth >= MAX_DEPTH || self.stack.contains(&number) {
            self.note(NoteKind::Different, "Forms nested too deeply are left out");
            return Some(());
        }
        if let Some(l) = d.get("OC") {
            if !self.layer(l).0 {
                return Some(());
            }
        }
        let mut inner = s.clone();
        let list = |k: &str| match file.key(d, k) {
            Obj::Array(v) => v.iter().filter_map(|v| file.get(v).num()).collect(),
            _ => Vec::new(),
        };
        if let [a, b, c, d, e, f] = list("Matrix")[..] {
            inner.m = mul(&[a, b, c, d, e, f], &s.m);
        }
        if let [x0, y0, x1, y1] = list("BBox")[..] {
            let corners = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]].map(|[x, y]| apply(&inner.m, x, y));
            inner.clip = intersect(s.clip, crate::page::bounds(corners).unwrap_or_default());
        }
        let ops = match self.shared.forms.get(&number) {
            Some(ops) if number != 0 => ops.clone(),
            _ => {
                let ops = match file.decoded(form) {
                    Ok(data) => operators(&data),
                    Err(e) => {
                        self.note(NoteKind::Missing, format!("A form cannot be unpacked: {e}"));
                        Operators::new()
                    }
                };
                let ops = Rc::new(ops);
                self.shared.forms.insert(number, ops.clone());
                ops
            }
        };
        let outer = self.group.clone();
        if outer.is_empty() {
            self.instances += 1;
            self.group = format!("x{}/{name}@{number}", self.instances);
        }
        self.stack.push(number);
        self.finish_run();
        let own = file.key(d, "Resources").dict().unwrap_or(res);
        let done = self.draw(&ops, own, inner, depth + 1);
        self.stack.pop();
        self.finish_run();
        self.group = outer;
        done
    }

    fn picture(&mut self, o: &Obj, s: &State, spaces: Option<&Dict>) {
        if !self.visible() {
            return;
        }
        let corners = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]].map(|[x, y]| apply(&s.m, x, y));
        let b = crate::page::bounds(corners).unwrap_or_default();
        let c = s.clip;
        if b[2] < c[0] || b[0] > c[2] || b[3] < c[1] || b[1] > c[3] {
            return self.note(NoteKind::Info, "Pictures outside the visible area are left out");
        }
        let straight = (corners[0][0] - b[0]).abs() < 1e-6 && (corners[0][1] - b[1]).abs() < 1e-6 && (corners[1][1] - corners[0][1]).abs() < 1e-6;
        let mut p = Picture { bounds: b.map(r4), corners: (!straight).then(|| corners.map(r4p)), z: self.z, ..Picture::default() };
        self.z += 1;
        match picture::unpack(self.shared.file, o, spaces, s.fill) {
            Ok(u) => (p.format, p.data, p.pixels) = (u.format, u.data, u.pixels),
            Err(e) => self.note(NoteKind::Missing, format!("Pictures cannot be unpacked: {e}")),
        }
        self.page.pictures.push(p);
    }
}

struct Arc {
    c: Point,
    r: f64,
    start: f64,
    span: f64,
    growing: bool,
}

/// A Bézier curve as an arc of a circle, if it is one.
fn arc(p: &[Point; 4]) -> Option<Arc> {
    let (t0, t3) = ([p[1][0] - p[0][0], p[1][1] - p[0][1]], [p[3][0] - p[2][0], p[3][1] - p[2][1]]);
    if t0[0].hypot(t0[1]) < 1e-9 || t3[0].hypot(t3[1]) < 1e-9 {
        return None;
    }
    let (n0, n3) = ([-t0[1], t0[0]], [-t3[1], t3[0]]);
    let det = n0[1] * n3[0] - n0[0] * n3[1];
    if det.abs() < 1e-12 {
        return None;
    }
    let (dx, dy) = (p[3][0] - p[0][0], p[3][1] - p[0][1]);
    let s = (dy * n3[0] - dx * n3[1]) / det;
    let c = [p[0][0] + s * n0[0], p[0][1] + s * n0[1]];
    let r = dist(p[0], c);
    let slack = (0.004 * r).max(0.01);
    if !(0.05..=5000.0).contains(&r) || (dist(p[3], c) - r).abs() > slack {
        return None;
    }
    for t in [0.25, 0.5, 0.75] {
        let u: f64 = 1.0 - t;
        let at = |k: usize| u.powi(3) * p[0][k] + 3.0 * u * u * t * p[1][k] + 3.0 * u * t * t * p[2][k] + t.powi(3) * p[3][k];
        if (dist([at(0), at(1)], c) - r).abs() > slack {
            return None;
        }
    }
    let growing = (p[0][0] - c[0]) * t0[1] - (p[0][1] - c[1]) * t0[0] > 0.0;
    let angle = |q: Point| (q[1] - c[1]).atan2(q[0] - c[0]).to_degrees();
    let (start, end) = (angle(p[0]), angle(p[3]));
    let span = if growing { end - start } else { start - end }.rem_euclid(360.0);
    (1e-6..=181.0).contains(&span).then_some(Arc { c, r, start, span, growing })
}

/// Bézier curves around one centre as arcs and circles.
fn arcs(segments: Vec<Segment>) -> Vec<Segment> {
    let mut out = Vec::with_capacity(segments.len());
    let mut k = 0;
    while k < segments.len() {
        let g = &segments[k];
        k += 1;
        let Some((first, a)) = (if let Segment::Bezier(p) = g { arc(p).map(|a| (p, a)) } else { None }) else {
            out.push(g.clone());
            continue;
        };
        let slack = (0.004 * a.r).max(0.01);
        let (begin, mut end, mut span) = (first[0], first[3], a.span);
        while span < 360.0 - 1e-6 {
            let Some(Segment::Bezier(p)) = segments.get(k) else { break };
            let Some(b) = arc(p) else { break };
            if b.growing != a.growing || (b.c[0] - a.c[0]).abs() > slack || (b.c[1] - a.c[1]).abs() > slack || (b.r - a.r).abs() > slack || dist(p[0], end) > slack {
                break;
            }
            span += b.span;
            end = p[3];
            k += 1;
        }
        if span >= 359.5 && dist(begin, end) <= slack {
            out.push(Segment::Circle { c: a.c, r: r4(a.r) });
            continue;
        }
        let (start, p, q) = if a.growing { (a.start, begin, end) } else { (a.start - span, end, begin) };
        let start = start.rem_euclid(360.0);
        out.push(Segment::Arc { c: a.c, a: p, b: q, r: r4(a.r), start: r4(start), end: r4(start + span.min(360.0)) });
    }
    out
}
