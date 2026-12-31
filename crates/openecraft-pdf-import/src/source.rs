//! Puts together the project a PDF file shows: its drawing, and wires, symbols, designations and
//! cross-references recognised in it instead of their lines.

use crate::functions::Devices;
use crate::kinds::{self, Kind};
use crate::page::{dist, round_to, Document, NoteKind, Page, Point, Segment};
use crate::plan::{place, plan, point, Place, Plan};
use crate::references::{self, Doubt as Reference};
use crate::symbols::{self, Drawing};
use crate::tags::{self, Tagged};
use crate::titles::{self, Title};
use crate::wires::{Doubt, NodeKind, SKEW};
use crate::{forms, graphics, terminals};
use openecraft_import::model::{self, Definition, Frame, Function, Loss, LossKind, Pin, Placement, Source};
use serde_json::json;
use std::collections::{BTreeMap, HashMap, HashSet};

const INTERRUPTION: &str = "pdf.interruption";
/// The place where a conductor goes on, and the end of its run.
const END: f64 = 0.15;
/// A line of a path lies on a wire.
const ON_WIRE: f64 = 0.05;
/// A title block the pages draw themselves.
const NO_TITLE_BLOCK: &str = "PDF";
const DROPPED: &str = "wires drawn only, as their page shows no circuit, by page";

struct Report {
    names: Vec<String>,
    losses: Vec<Loss>,
}

impl Report {
    fn add(&mut self, kind: LossKind, text: &str, count: usize, page: usize) {
        if count > 0 {
            self.losses.push(Loss { kind, text: text.into(), count, place: self.names[page].clone() });
        }
    }
}

fn page_names(doc: &Document, titles: &[Title]) -> Vec<String> {
    let distinct = |keys: Vec<String>| keys.iter().collect::<HashSet<_>>().len() == keys.len();
    let labels: Vec<String> = doc.pages.iter().map(|p| p.label.trim().to_string()).collect();
    if labels.iter().all(|l| !l.is_empty()) && distinct(labels.clone()) {
        return labels;
    }
    if titles.iter().all(|t| !t.number.is_empty()) && distinct(titles.iter().map(|t| format!("={}+{}/{}", t.function, t.place, t.number)).collect()) {
        return titles.iter().map(|t| t.number.clone()).collect();
    }
    (1..=doc.pages.len()).map(|k| k.to_string()).collect()
}

/// The paths and texts of a page the project draws itself.
#[derive(Default)]
struct Taken {
    paths: HashSet<usize>,
    texts: HashSet<usize>,
}

/// The paths that are wires in whole, and the dots on them.
fn wired(page: &Page, d: &Drawing) -> HashSet<usize> {
    let w = &d.wiring;
    let mut of: HashMap<usize, Vec<(Point, Point)>> = HashMap::new();
    for l in w.wires.iter().filter(|l| !l.graphic) {
        for p in &l.paths {
            of.entry(*p).or_default().push((l.a, l.b));
        }
    }
    let on = |lines: &[(Point, Point)], p: Point| lines.iter().any(|(a, b)| crate::labels::from_line(p, *a, *b) <= ON_WIRE);
    let covered = |lines: &[(Point, Point)], s: &Segment| match s {
        Segment::Line(a, b) => (a[0] - b[0]).abs().min((a[1] - b[1]).abs()) <= SKEW.max(ON_WIRE) && [0.05, 0.5, 0.95].iter().all(|t| on(lines, [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t])),
        _ => false,
    };
    let mut out: HashSet<usize> = of.iter().filter(|(p, lines)| page.paths[**p].segments.iter().all(|s| covered(lines, s))).map(|p| *p.0).collect();
    let dots: Vec<Point> = w.nodes.iter().filter(|n| n.kind == NodeKind::Dot && n.wires.iter().any(|k| !w.wires[*k].graphic)).map(|n| n.at).collect();
    let is_dot = |p: &crate::page::Path| p.fill.is_some() && p.segments.iter().any(|s| matches!(s, Segment::Circle { c, .. } if dots.iter().any(|d| dist(*c, *d) <= ON_WIRE)));
    out.extend(page.paths.iter().enumerate().filter(|p| is_dot(p.1)).map(|p| p.0));
    out
}

struct Sheet {
    drawing: Drawing,
    plan: Plan,
    tags: BTreeMap<usize, Tagged>,
}

/// A connection by its page, group and index, and the net it is in.
type Named = ((usize, usize, usize), Option<usize>);

/// A terminal by its page and group, and the net it is in.
type Numbered = (usize, usize, Option<usize>);

/// Takes names away that would join connections of different nets: a project joins equal names of one device.
fn clear_conflicts(sheets: &mut [Option<Sheet>], report: &mut Report) {
    let mut by: BTreeMap<(String, String), Vec<(Named, bool)>> = BTreeMap::new();
    let mut numbers: BTreeMap<(String, String), Vec<Numbered>> = BTreeMap::new();
    for (p, s) in sheets.iter().enumerate().filter_map(|(p, s)| Some((p, s.as_ref()?))) {
        for (g, t) in s.tags.iter().filter(|t| s.plan.symbols[*t.0] && !t.1.tag.is_empty()) {
            let group = &s.drawing.groups[*g];
            if !t.number.is_empty() {
                let net = group.pins[0].wire.map(|k| s.drawing.wiring.net_of[k]);
                numbers.entry((t.tag.clone(), t.number.clone())).or_default().push((p, *g, net));
            }
            for (i, name) in t.names.iter().enumerate().filter(|n| !n.1.is_empty()) {
                let net = group.pins[i].wire.map(|k| s.drawing.wiring.net_of[k]);
                by.entry((t.tag.clone(), name.clone())).or_default().push((((p, *g, i), net), group.mark));
            }
        }
    }
    for list in numbers.into_values().filter(|l| l.len() > 1) {
        let first = list[0];
        if first.2.is_some() && list.iter().all(|n| (n.0, n.2) == (first.0, first.2)) {
            continue;
        }
        report.add(LossKind::Ambiguous, "number of a terminal at several places in different nets, left out", list.len(), first.0);
        for (p, g, _) in list {
            if let Some(t) = sheets[p].as_mut().and_then(|s| s.tags.get_mut(&g)) {
                t.number.clear();
            }
        }
    }
    for list in by.into_values() {
        // A mark without a conductor shows a connection a second time and joins nothing new.
        let drawn: Vec<&Named> = list.iter().filter(|n| !n.1).map(|n| &n.0).collect();
        let Some(first) = drawn.first() else { continue };
        if drawn.len() < 2 || first.1.is_some() && drawn.iter().all(|n| n.0 .0 == first.0 .0 && n.1 == first.1) {
            continue;
        }
        let at = first.0 .0;
        report.add(LossKind::Ambiguous, "name of a connection at several places in different nets, left out", drawn.len(), at);
        for (((p, g, i), _), _) in list {
            if let Some(t) = sheets[p].as_mut().and_then(|s| s.tags.get_mut(&g)) {
                t.names[i].clear();
            }
        }
    }
}

#[derive(Default)]
struct Symbols {
    devices: Devices,
    definitions: BTreeMap<String, Definition>,
    keys: HashMap<String, String>,
    tags: HashSet<String>,
}

impl Symbols {
    /// The key of a definition: symbols that look the same share one.
    fn key(&mut self, d: Definition) -> String {
        let pins: Vec<Place> = d.pins.iter().map(|p| place([p.at.0, p.at.1])).collect();
        let look = format!("{:?} {pins:?} {:?} {}", d.function, d.bridges, looks(&d.graphics));
        if let Some(k) = self.keys.get(&look) {
            return k.clone();
        }
        let key = format!("pdf.symbol_{}", self.keys.len() + 1);
        self.definitions.insert(key.clone(), Definition { key: key.clone(), name: format!("PDF {}{}", kind(d.function), self.keys.len() + 1), ..d });
        self.keys.insert(look, key.clone());
        key
    }
}

fn kind(f: Function) -> &'static str {
    match f {
        Function::Coil => "coil ",
        Function::Contact(_) => "contact ",
        Function::Terminal => "terminal ",
        _ => "",
    }
}

/// The graphics to a tenth of a millimetre, as copies of a symbol are drawn at rounded places.
fn looks(graphics: &[model::Graphic]) -> String {
    use model::Graphic;
    let r = |v: f64| (v * 10.0).round() as i64;
    graphics.iter().map(|g| match g {
        Graphic::Path { points, closed, filled, dashed, width, color } => format!("{:?}{closed}{filled}{dashed}{width}{color:?}", points.iter().map(|p| (r(p.0), r(p.1))).collect::<Vec<_>>()),
        Graphic::Circle { center, radius, filled, color } => format!("{}/{}/{}{filled}{color:?}", r(center.0), r(center.1), r(*radius)),
        g => format!("{g:?}"),
    }).collect::<Vec<_>>().join(";")
}

/// The symbols, wires and interruptions of a page, and what of it the page need not draw any more.
fn electrical(number: usize, page: &Page, s: &Sheet, names: &BTreeMap<(usize, usize), String>, symbols: &mut Symbols, out: &mut model::Page, report: &mut Report) -> Taken {
    let mut taken = Taken { paths: wired(page, &s.drawing), ..Taken::default() };
    for (k, r) in s.plan.runs.iter().enumerate() {
        let points = r.points.iter().map(|p| point(*p)).map(|p| (p[0], p[1])).collect();
        // The number stays a text of the drawing.
        let source = BTreeMap::from([("hide_labels".to_string(), json!(true))]);
        out.wires.push(model::Wire { id: format!("pdf-{number}-{}-{k}", r.net), points, number: r.number.clone(), source, ..model::Wire::default() });
    }
    let w = &s.drawing.wiring;
    out.junctions = w.nodes.iter().filter(|n| matches!(n.kind, NodeKind::Branch | NodeKind::Dot) && n.wires.iter().any(|k| !w.wires[*k].graphic)).map(|n| (n.at[0], n.at[1])).collect();
    let (mut untagged, mut unclear, mut second, mut unnumbered) = (0, 0, 0, 0);
    let nothing = Tagged::default();
    let mut held: Vec<Point> = Vec::new();
    for (g, group) in s.drawing.groups.iter().enumerate().filter(|g| s.plan.symbols[g.0]) {
        let t = s.tags.get(&g).unwrap_or(&nothing);
        let from = place([group.frame[0], group.frame[1]]);
        let pins: Vec<Pin> = group.pins.iter().map(|p| {
            let at = place(p.at);
            Pin { at: ((at.0 - from.0) as f64 / 100.0, (at.1 - from.1) as f64 / 100.0), ..Pin::default() }
        }).collect();
        held.extend(group.pins.iter().map(|p| point(place(p.at))));
        let terminal = terminals::is_terminal(page, group, &t.tag);
        let bridges = if terminal { (1..pins.len()).map(|j| (0, j)).collect() } else { Vec::new() };
        let function = if terminal && !t.tag.is_empty() { Function::Terminal } else { symbols.devices.function(page, group, t) };
        let contact = matches!(function, Function::Contact(_));
        let label = if t.tag.is_empty() { String::new() } else { t.number.clone() };
        unnumbered += usize::from(t.labelled || !bridges.is_empty() && label.is_empty());
        let paths: Vec<_> = group.paths.iter().map(|k| &page.paths[*k]).collect();
        let definition = Definition { function, graphics: graphics::symbol(&paths, point(from)), pins, bridges, show_tag: Some(false), shows_label: true, ..Definition::default() };
        untagged += usize::from(t.tag.is_empty());
        unclear += t.unclear.len();
        second += t.second.len();
        out.placements.push(Placement {
            id: format!("pdf-{number}-{g}"),
            definition: symbols.key(definition),
            at: (point(from)[0], point(from)[1]),
            auxiliary: !t.tag.is_empty() && !contact && function != Function::Terminal && !symbols.tags.insert(t.tag.clone()),
            tag: t.tag.clone(),
            label,
            pin_names: t.names.clone(),
            ..Placement::default()
        });
        taken.paths.extend(&group.paths);
    }
    report.add(LossKind::Ambiguous, "symbol without a clear device tag beside it", untagged, number);
    report.add(LossKind::Ambiguous, "connection with several texts that may be its name, left without one", unclear, number);
    report.add(LossKind::Ambiguous, "connection with a second text that may be its name", second, number);
    report.add(LossKind::Ambiguous, "terminal without a clear number", unnumbered, number);
    // The ends of the runs, and what is there.
    let mut count: BTreeMap<Place, usize> = BTreeMap::new();
    for r in &s.plan.runs {
        for p in [r.points[0], r.points[r.points.len() - 1]] {
            *count.entry(p).or_default() += 1;
        }
    }
    let (mut open, mut lost) = (0, 0);
    for (k, i) in s.drawing.interruptions.iter().enumerate() {
        held.push(i.at);
        let near = count.keys().map(|p| point(*p)).min_by(|a, b| dist(*a, i.at).total_cmp(&dist(*b, i.at)));
        let Some(q) = near.filter(|q| dist(*q, i.at) <= END) else {
            lost += 1;
            continue;
        };
        let name = names.get(&(number, k)).cloned().unwrap_or_default();
        let mut values = model::Values::new();
        if name.is_empty() {
            open += 1;
            values.insert("function.xref_display".into(), json!("Never"));
        } else {
            taken.texts.extend(&i.texts);
        }
        symbols.definitions.entry(INTERRUPTION.into()).or_insert_with(|| Definition { key: INTERRUPTION.into(), name: "PDF interruption".into(), function: Function::Interruption, pins: vec![Pin { name: "1".into(), ..Pin::default() }], show_tag: Some(false), ..Definition::default() });
        out.placements.push(Placement { id: format!("pdf-{number}-i{k}"), definition: INTERRUPTION.into(), at: (q[0], q[1]), label: name, values, ..Placement::default() });
    }
    report.add(LossKind::Ambiguous, "wire that goes on on another sheet without a proved other end, not connected", open, number);
    report.add(LossKind::GraphicOnly, "wire that goes on on another sheet, drawn only", lost, number);
    let loose = count.iter().filter(|c| *c.1 == 1 && !held.iter().any(|h| dist(point(*c.0), *h) <= END)).count();
    report.add(LossKind::Ambiguous, "end of a wire with nothing recognised there", loose, number);
    report.add(LossKind::GraphicOnly, "net drawn only, as it touches another one it is not connected with", s.plan.touching, number);
    report.add(LossKind::GraphicOnly, "symbol drawn only, as another one lies over its connections", s.plan.overlaid, number);
    taken
}

fn findings(number: usize, s: &Sheet, kind: Kind, report: &mut Report) {
    let d = &s.drawing;
    let count = |doubt| d.wiring.findings.iter().chain(&d.findings).filter(|f| f.doubt == doubt).count();
    if kind == Kind::Circuit {
        report.add(LossKind::Ambiguous, "place where lines may be connected, not connected", count(Doubt::Connection), number);
        report.add(LossKind::Ambiguous, "wire with several texts that may be its number, left without one", count(Doubt::Number), number);
        report.add(LossKind::Ambiguous, "line in the box of a device that may be a wire, drawn only", count(Doubt::InBox), number);
    }
    report.add(LossKind::Ambiguous, "page that may be a circuit, its wires are drawn only", usize::from(kind == Kind::Unclear), number);
}

/// The wires given up on pages without a circuit: one sentence that names each page with their number.
fn dropped(sheets: &[Option<Sheet>], names: &[String]) -> Option<Loss> {
    let all: Vec<(&String, usize)> = names.iter().zip(sheets).filter_map(|(n, s)| Some((n, s.as_ref()?.drawing.dropped))).filter(|p| p.1 > 0).collect();
    let pages: Vec<String> = all.iter().map(|(n, count)| format!("{n} ({count})")).collect();
    (!all.is_empty()).then(|| Loss { kind: LossKind::GraphicOnly, text: format!("{DROPPED}: {}", pages.join(", ")), count: all.iter().map(|p| p.1).sum(), place: String::new() })
}

/// The project a PDF file shows. `name`: that of the project.
pub fn source(doc: &Document, name: &str) -> Source {
    let titles = titles::read(doc);
    let mut report = Report { names: page_names(doc, &titles), losses: Vec::new() };
    let mut drawings: Vec<Option<Drawing>> = doc.pages.iter().map(|p| (!p.scan).then(|| symbols::recognise(p))).collect();
    let kinds = kinds::decide(doc, &mut drawings);
    let joined = references::join(doc, &drawings, &kinds);
    let style = tags::style(doc.pages.iter().zip(&kinds).filter(|p| *p.1 == Kind::Circuit).map(|p| p.0));
    let mut sheets: Vec<Option<Sheet>> = drawings.into_iter().zip(&doc.pages).zip(&kinds).map(|((d, page), kind)| {
        let mut drawing = d?;
        if *kind != Kind::Circuit {
            drawing.groups = terminals::marks(page);
            drawing.interruptions.clear();
        }
        let plan = plan(&mut drawing, *kind == Kind::Circuit);
        let tags = if *kind == Kind::Circuit { tags::read(page, &drawing, style) } else { tags::read_marks(page, &drawing) };
        Some(Sheet { drawing, plan, tags })
    }).collect();
    clear_conflicts(&mut sheets, &mut report);

    let mut src = Source { name: name.into(), format: "pdf".into(), ..Source::default() };
    let mut descriptions: HashMap<usize, &str> = HashMap::new();
    for b in doc.bookmarks.iter().filter(|b| !b.title.trim().is_empty()) {
        if let Some(p) = b.page {
            descriptions.entry(p).or_insert(b.title.trim());
        }
    }
    let mut symbols = Symbols::default();
    for (s, (g, t)) in sheets.iter().flatten().flat_map(|s| s.tags.iter().map(move |t| (s, t))) {
        if s.plan.symbols[*g] {
            symbols.devices.add(t);
        }
    }
    for (k, page) in doc.pages.iter().enumerate() {
        let title = &titles[k];
        let frame = format!("PDF {} × {} mm", round_to(page.width, 1), round_to(page.height, 1));
        src.frames.entry(frame.clone()).or_insert_with(|| Frame { name: frame.clone(), width: page.width, height: page.height, ..Frame::default() });
        let mut out = model::Page { name: report.names[k].clone(), title: descriptions.get(&k).map_or(title.title.clone(), |d| d.to_string()), frame, ..model::Page::default() };
        if out.name == title.number {
            (out.function, out.location) = (title.function.clone(), title.place.clone());
        } else if !title.number.is_empty() {
            out.source.insert("pdf.sheet".into(), json!(title.number));
        }
        out.source.insert("pdf.page".into(), json!((k + 1).to_string()));
        for (key, value) in [("page.created_by", &title.author), ("page.created", &title.date)] {
            if !value.is_empty() {
                out.title_block.insert(key.into(), value.clone());
            }
        }
        if !title.file.is_empty() {
            out.source.insert("pdf.file".into(), json!(title.file));
        }
        let taken = match &sheets[k] {
            Some(s) => {
                findings(k, s, kinds[k], &mut report);
                electrical(k, page, s, &joined.names, &mut symbols, &mut out, &mut report)
            }
            None => {
                report.add(LossKind::GraphicOnly, "scanned page, taken over as a picture", 1, k);
                Taken::default()
            }
        };
        out.kind = json!(if kinds[k] == Kind::Circuit || !out.placements.is_empty() { "Schematic" } else { "Graphic" });
        out.shapes = page.paths.iter().enumerate().filter(|p| !taken.paths.contains(&p.0)).flat_map(|p| graphics::shapes(p.1)).collect();
        let mut texts: Vec<_> = page.texts.iter().enumerate().filter(|(i, t)| !t.hidden && !taken.texts.contains(i)).map(|(_, t)| (t, graphics::text(t))).collect();
        report.add(LossKind::Missing, "web link without a text", graphics::links(&page.links, &mut texts), k);
        report.add(LossKind::Missing, "link to another page", page.links.iter().filter(|l| l.page.is_some()).count(), k);
        report.add(LossKind::Missing, "link to another file", page.links.iter().filter(|l| l.uri.starts_with("file:")).count(), k);
        report.add(LossKind::Ambiguous, "text whose characters the file does not name for sure", texts.iter().filter(|t| !t.0.sure).count(), k);
        report.add(LossKind::Missing, "hidden text", page.texts.iter().filter(|t| t.hidden).count(), k);
        out.texts = texts.into_iter().map(|t| t.1).collect();
        for (i, p) in page.pictures.iter().enumerate() {
            if p.data.is_empty() {
                report.add(LossKind::Missing, "picture that cannot be read", 1, k);
                continue;
            }
            let (image, crooked) = graphics::image(p, format!("{}-{}", k + 1, i + 1));
            report.add(LossKind::Different, "turned or skewed picture, taken over upright", usize::from(crooked), k);
            out.images.push(image);
        }
        src.pages.push(out);
    }
    src.definitions = symbols.definitions;
    for (doubt, page) in joined.doubts {
        report.add(LossKind::Ambiguous, match doubt {
            Reference::Target => "cross-reference to a sheet that is not found or not clear",
            Reference::Several => "cross-reference with several possible other ends, not connected",
            Reference::Link => "cross-reference and link of the file lead to different places, not connected",
            Reference::SameName => "interruption without a reference, though just one other one has its name; not connected",
        }, 1, page);
    }
    for n in &doc.notes {
        let kind = match n.kind {
            NoteKind::Missing => LossKind::Missing,
            NoteKind::GraphicOnly => LossKind::GraphicOnly,
            NoteKind::Different => LossKind::Different,
            NoteKind::Info => LossKind::Note,
        };
        src.losses.push(Loss { kind, text: n.text.clone(), count: n.count, place: n.page.map(|p| report.names[p].clone()).unwrap_or_default() });
    }
    src.losses.extend(report.losses);
    src.losses.extend(dropped(&sheets, &report.names));
    if !doc.attachments.is_empty() {
        src.losses.push(Loss { kind: LossKind::Missing, text: "attached file".into(), count: doc.attachments.len(), place: String::new() });
    }
    if let Some(t) = doc.info.get("Title").map(|t| t.trim()).filter(|t| !t.is_empty()) {
        src.info.insert("project.description".into(), t.into());
    }
    // The pages draw their title block themselves.
    src.forms = json!({ "title_blocks": [{ "name": NO_TITLE_BLOCK, "items": [] }], "default_title_block": NO_TITLE_BLOCK });
    forms::share(&mut src);
    src
}

#[cfg(test)]
mod tests;
