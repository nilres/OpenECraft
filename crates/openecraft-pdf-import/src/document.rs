//! The parts of a PDF file around its pages: the page tree, labels, bookmarks, links and attached files.

use crate::content::{apply, Matrix, Reader, Shared};
use crate::font::utf16;
use crate::notes::Drawn;
use crate::page::{bounds, round_to, Attachment, Bookmark, Document, Link, Note, NoteKind, Page, Point};
use openecraft_i18n::tr;
use openecraft_scan::pdf::{Dict, File, Obj};
use std::collections::{HashMap, HashSet};

const MM: f64 = 25.4 / 72.0;
const MAX_NODES: usize = 200_000;

/// A text outside the pages.
pub fn text(o: &Obj) -> String {
    let Obj::Str(b) = o else { return o.name().unwrap_or_default().to_string() };
    let s = match b.as_slice() {
        [0xfe, 0xff, rest @ ..] => utf16(rest),
        [0xff, 0xfe, rest @ ..] => String::from_utf16_lossy(&rest.chunks_exact(2).map(|p| u16::from_le_bytes([p[0], p[1]])).collect::<Vec<_>>()),
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        b => std::str::from_utf8(b).map_or_else(|_| b.iter().map(|b| *b as char).collect(), str::to_string),
    };
    s.trim_matches(['\0', ' ', '\r', '\n', '\t']).to_string()
}

#[derive(Clone, Default)]
struct Node {
    number: u32,
    dict: Dict,
    resources: Dict,
    media: Option<[f64; 4]>,
    crop: Option<[f64; 4]>,
    rotate: i64,
}

struct Reading<'a> {
    file: &'a File,
    root: Dict,
    pages: HashMap<u32, usize>,
    bases: Vec<Matrix>,
}

fn walk(file: &File, node: &Obj, inherit: &Node, seen: &mut HashSet<u32>, out: &mut Vec<Node>) {
    let mut here = inherit.clone();
    if let Obj::Ref(n) = node {
        if !seen.insert(*n) {
            return;
        }
        here.number = *n;
    }
    let Some(d) = file.get(node).dict() else { return };
    if seen.len() > MAX_NODES {
        return;
    }
    if let Some(r) = file.key(d, "Resources").dict() {
        here.resources = r.clone();
    }
    let frame = |k: &str| match file.key(d, k) {
        Obj::Array(v) => match v.iter().filter_map(|v| file.get(v).num()).collect::<Vec<_>>()[..] {
            [a, b, c, d] => Some([a.min(c), b.min(d), a.max(c), b.max(d)]),
            _ => None,
        },
        _ => None,
    };
    here.media = frame("MediaBox").or(here.media);
    here.crop = frame("CropBox").or(here.crop);
    here.rotate = file.num(d, "Rotate").map_or(here.rotate, |r| (r as i64).rem_euclid(360));
    if let Obj::Array(kids) = file.key(d, "Kids") {
        for k in kids {
            walk(file, k, &here, seen, out);
        }
    } else {
        here.dict = d.clone();
        out.push(here);
    }
}

/// From the units of a page to millimetres on the sheet as it is read, and the size of that sheet.
fn sheet(n: &Node) -> (Matrix, f64, f64) {
    let media = n.media.unwrap_or([0.0, 0.0, 595.0, 842.0]);
    let mut b = n.crop.map_or(media, |c| [c[0].max(media[0]), c[1].max(media[1]), c[2].min(media[2]), c[3].min(media[3])]);
    if b[2] - b[0] < 1.0 || b[3] - b[1] < 1.0 {
        b = [0.0, 0.0, 595.0, 842.0];
    }
    let (w, h) = (b[2] - b[0], b[3] - b[1]);
    let (m, w, h) = match n.rotate {
        90 => ([0.0, 1.0, 1.0, 0.0, -b[1], -b[0]], h, w),
        180 => ([-1.0, 0.0, 0.0, 1.0, b[2], -b[1]], w, h),
        270 => ([0.0, -1.0, -1.0, 0.0, b[3], b[2]], h, w),
        _ => ([1.0, 0.0, 0.0, -1.0, -b[0], b[3]], w, h),
    };
    (m.map(|v| v * MM), w * MM, h * MM)
}

fn roman(mut n: i64) -> String {
    let mut out = String::new();
    for (v, s) in [(1000, "m"), (900, "cm"), (500, "d"), (400, "cd"), (100, "c"), (90, "xc"), (50, "l"), (40, "xl"), (10, "x"), (9, "ix"), (5, "v"), (4, "iv"), (1, "i")] {
        while n >= v && out.len() < 64 {
            out += s;
            n -= v;
        }
    }
    out
}

fn letters(n: i64) -> String {
    let n = n.max(1) - 1;
    String::from((b'a' + (n % 26) as u8) as char).repeat((n / 26 + 1).min(64) as usize)
}

/// Where a link or bookmark leads.
#[derive(Default)]
struct Target {
    page: Option<usize>,
    at: Option<Point>,
    frame: Option<[f64; 4]>,
}

impl Reading<'_> {
    /// The entries of a tree of names or numbers.
    fn tree(&self, root: &Obj, key: &str) -> Vec<(Obj, Obj)> {
        let (mut out, mut open, mut seen) = (Vec::new(), vec![root.clone()], 0);
        while let Some(n) = open.pop() {
            seen += 1;
            let Some(d) = self.file.get(&n).dict().filter(|_| seen < MAX_NODES) else { continue };
            if let Obj::Array(v) = self.file.key(d, key) {
                out.extend(v.chunks_exact(2).map(|p| (self.file.get(&p[0]).clone(), p[1].clone())));
            }
            if let Obj::Array(kids) = self.file.key(d, "Kids") {
                open.extend(kids.iter().rev().cloned());
            }
        }
        out
    }

    fn labels(&self, count: usize) -> Vec<String> {
        let mut parts: Vec<(i64, Dict)> = self.root.get("PageLabels").map(|l| self.tree(l, "Nums")).unwrap_or_default().iter().filter_map(|(k, v)| Some((k.num()? as i64, self.file.get(v).dict()?.clone()))).collect();
        parts.sort_by_key(|p| p.0);
        (0..count as i64)
            .map(|k| {
                let Some((from, d)) = parts.iter().rev().find(|p| p.0 <= k) else { return String::new() };
                let n = self.file.num(d, "St").unwrap_or(1.0) as i64 + k - from;
                let number = match self.file.key(d, "S").name() {
                    Some("D") => n.to_string(),
                    Some("R") => roman(n).to_uppercase(),
                    Some("r") => roman(n),
                    Some("A") => letters(n).to_uppercase(),
                    Some("a") => letters(n),
                    _ => String::new(),
                };
                text(self.file.key(d, "P")) + &number
            })
            .collect()
    }

    fn named(&self) -> HashMap<Vec<u8>, Obj> {
        let mut out: HashMap<Vec<u8>, Obj> = HashMap::new();
        if let Some(d) = self.file.key(&self.root, "Dests").dict() {
            out.extend(d.iter().map(|(k, v)| (k.clone().into_bytes(), v.clone())));
        }
        if let Some(t) = self.file.key(&self.root, "Names").dict().and_then(|n| n.get("Dests")) {
            out.extend(self.tree(t, "Names").into_iter().filter_map(|(k, v)| if let Obj::Str(b) = k { Some((b, v)) } else { None }));
        }
        out
    }

    fn target(&self, o: &Obj, named: &HashMap<Vec<u8>, Obj>) -> Target {
        let mut o = self.file.get(o).clone();
        for _ in 0..4 {
            let next = match &o {
                Obj::Str(b) => named.get(b),
                Obj::Name(n) => named.get(n.as_bytes()),
                Obj::Dict(d) => d.get("D"),
                _ => None,
            };
            match next {
                Some(n) => o = self.file.get(n).clone(),
                None => break,
            }
        }
        let Obj::Array(v) = &o else { return Target::default() };
        let page = match v.first() {
            Some(Obj::Ref(n)) => self.pages.get(n).copied(),
            Some(Obj::Num(n)) => Some(*n as usize).filter(|n| *n < self.bases.len()),
            _ => None,
        };
        let Some(base) = page.map(|p| &self.bases[p]) else { return Target::default() };
        let n: Vec<f64> = v.iter().skip(2).map_while(|v| self.file.get(v).num()).collect();
        let on = |x: f64, y: f64| apply(base, x, y).map(|v| round_to(v, 4));
        match (v.get(1).and_then(|k| self.file.get(k).name()), n.as_slice()) {
            (Some("XYZ"), [x, y, ..]) => Target { page, at: Some(on(*x, *y)), frame: None },
            (Some("FitR"), [a, b, c, d, ..]) => Target { page, at: None, frame: bounds([on(*a, *b), on(*c, *d)]) },
            _ => Target { page, ..Target::default() },
        }
    }

    /// The texts AutoCAD notes over letters drawn as lines.
    fn drawn(&self, n: &Node, base: &Matrix) -> Vec<Drawn> {
        let Obj::Array(list) = self.file.key(&n.dict, "Annots") else { return Vec::new() };
        let dicts = list.iter().filter_map(|a| self.file.get(a).dict()).filter(|d| text(self.file.key(d, "T")) == crate::notes::TITLE);
        dicts.filter_map(|d| {
            let Obj::Array(r) = self.file.key(d, "Rect") else { return None };
            let [x0, y0, x1, y1] = r.iter().filter_map(|v| self.file.get(v).num()).collect::<Vec<_>>()[..] else { return None };
            Some(Drawn { text: text(self.file.key(d, "Contents")), bounds: bounds([apply(base, x0, y0), apply(base, x1, y1)])? })
        }).collect()
    }

    fn links(&self, n: &Node, base: &Matrix, named: &HashMap<Vec<u8>, Obj>) -> Vec<Link> {
        let Obj::Array(list) = self.file.key(&n.dict, "Annots") else { return Vec::new() };
        let mut out = Vec::new();
        for a in list {
            let Some(d) = self.file.get(a).dict().filter(|d| self.file.key(d, "Subtype").name() == Some("Link")) else { continue };
            let Obj::Array(r) = self.file.key(d, "Rect") else { continue };
            let [x0, y0, x1, y1] = r.iter().filter_map(|v| self.file.get(v).num()).collect::<Vec<_>>()[..] else { continue };
            let mut link = Link { bounds: bounds([apply(base, x0, y0), apply(base, x1, y1)]).unwrap_or_default().map(|v| round_to(v, 4)), ..Link::default() };
            let action = self.file.key(d, "A").dict();
            let kind = action.and_then(|a| self.file.key(a, "S").name());
            let to = d.get("Dest").or_else(|| action.filter(|_| kind == Some("GoTo")).and_then(|a| a.get("D")));
            if let Some(to) = to {
                let t = self.target(to, named);
                (link.page, link.at, link.frame) = (t.page, t.at, t.frame);
            } else if let Some(a) = action.filter(|_| kind == Some("URI")) {
                link.uri = text(self.file.key(a, "URI"));
            } else if let Some(a) = action.filter(|_| matches!(kind, Some("Launch" | "GoToR"))) {
                let file = self.file.key(a, "F");
                let name = text(file.dict().map_or(file, |d| self.file.key(d, "F")));
                if !name.is_empty() {
                    link.uri = format!("file:{name}");
                }
            }
            if link.page.is_some() || !link.uri.is_empty() {
                out.push(link);
            }
        }
        out
    }

    fn bookmarks(&self, named: &HashMap<Vec<u8>, Obj>) -> Vec<Bookmark> {
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        let mut open = vec![(self.file.key(&self.root, "Outlines").dict().and_then(|d| d.get("First")).cloned(), 0)];
        while let Some((o, level)) = open.pop() {
            let Some(o) = o else { continue };
            if matches!(o, Obj::Ref(n) if !seen.insert(n)) || out.len() > MAX_NODES {
                continue;
            }
            let Some(d) = self.file.get(&o).dict() else { continue };
            let action = self.file.key(d, "A").dict().filter(|a| self.file.key(a, "S").name() == Some("GoTo"));
            let to = d.get("Dest").or_else(|| action.and_then(|a| a.get("D")));
            out.push(Bookmark { title: text(self.file.key(d, "Title")), page: to.and_then(|t| self.target(t, named).page), level });
            open.push((d.get("Next").cloned(), level));
            open.push((d.get("First").cloned(), level + 1));
        }
        out
    }

    fn attachments(&self, nodes: &[Node]) -> Vec<Attachment> {
        let mut specs: Vec<Obj> = self.file.key(&self.root, "Names").dict().and_then(|n| n.get("EmbeddedFiles")).map(|t| self.tree(t, "Names")).unwrap_or_default().into_iter().map(|(_, v)| v).collect();
        for n in nodes {
            if let Obj::Array(list) = self.file.key(&n.dict, "Annots") {
                specs.extend(list.iter().filter_map(|a| self.file.get(a).dict()?.get("FS")).cloned());
            }
        }
        let mut out: Vec<Attachment> = Vec::new();
        for s in &specs {
            let Some(d) = self.file.get(s).dict() else { continue };
            let Some(files) = self.file.key(d, "EF").dict() else { continue };
            let Some(data) = files.get("UF").or_else(|| files.get("F")).and_then(|o| self.file.decoded(self.file.get(o)).ok()) else { continue };
            let name = ["UF", "F"].iter().map(|k| text(self.file.key(d, k))).find(|n| !n.is_empty()).unwrap_or_default();
            if !out.iter().any(|a| a.name == name && a.data == data) {
                out.push(Attachment { name, data });
            }
        }
        out
    }
}

/// Reads a PDF file.
pub fn read(bytes: &[u8]) -> Result<Document, String> {
    let (file, trailer) = crate::objects::read(bytes)?;
    let root = file.key(&trailer, "Root").dict().cloned().unwrap_or_default();
    let mut nodes = Vec::new();
    if let Some(p) = root.get("Pages") {
        walk(&file, p, &Node::default(), &mut HashSet::new(), &mut nodes);
    }
    if nodes.is_empty() {
        return Err(tr("The PDF file has no pages").to_string());
    }
    let sheets: Vec<_> = nodes.iter().map(sheet).collect();
    let r = Reading { file: &file, root, pages: nodes.iter().enumerate().map(|(k, n)| (n.number, k)).collect(), bases: sheets.iter().map(|s| s.0).collect() };
    let named = r.named();
    let hidden = file.key(&r.root, "OCProperties").dict().and_then(|d| file.key(d, "D").dict()).map(|d| file.key(d, "OFF"));
    let hidden = if let Some(Obj::Array(v)) = hidden { v.iter().filter_map(|o| if let Obj::Ref(n) = o { Some(*n) } else { None }).collect() } else { Vec::new() };
    let mut doc = Document { bookmarks: r.bookmarks(&named), attachments: r.attachments(&nodes), ..Document::default() };
    if let Some(info) = file.key(&trailer, "Info").dict() {
        doc.info = info.iter().map(|(k, v)| (k.clone(), text(file.get(v)))).filter(|(_, v)| !v.is_empty()).collect();
    }
    let mut shared = Shared::new(&file, hidden);
    for (k, ((n, (base, w, h)), label)) in nodes.iter().zip(&sheets).zip(r.labels(nodes.len())).enumerate() {
        let parts = match file.key(&n.dict, "Contents") {
            Obj::Array(v) => v.iter().map(|o| file.get(o)).collect(),
            o => vec![o],
        };
        let mut content = Vec::new();
        for p in parts {
            match file.decoded(p) {
                Ok(data) => {
                    content.extend(data);
                    content.push(b'\n');
                }
                Err(e) => doc.notes.push(Note { kind: NoteKind::Missing, text: format!("Content of the page cannot be unpacked: {e}"), page: Some(k), count: 1 }),
            }
        }
        let page = Page { width: round_to(*w, 4), height: round_to(*h, 4), label, links: r.links(n, base, &named), ..Page::default() };
        let (mut page, notes) = Reader::read(&mut shared, page, &content, &n.resources, *base);
        crate::notes::letters(&mut page, &r.drawn(n, base));
        crate::symbols::join_fills(&mut page);
        crate::strokes::tidy(&mut page);
        crate::symbols::join_nodes(&mut page);
        crate::strokes::square_up(&mut page);
        crate::symbols::join_arrows(&mut page);
        crate::symbols::join_boxes(&mut page);
        doc.pages.push(page);
        doc.notes.extend(notes.into_iter().map(|n| Note { page: Some(k), ..n }));
    }
    Ok(doc)
}
