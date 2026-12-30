//! Connection points of the blocks of a drawing. DWG and DXF have none: electrical blocks draw them as a short line that
//! starts at the outline of the device and leads out of it, with the designation beside it. A block gets connection points
//! only if nothing else is drawn outside of its outline and every such line has a designation of its own at every
//! reference of the block.

use super::symbols::Insert;
use super::*;

/// The longest line of a connection point, in mm of the drawing.
const LONGEST: f32 = 5.01;
/// How far the designation is at most from the middle of the line.
const NEAR: f32 = 3.0;
/// Another text that is hardly further away makes the designation doubtful.
const DOUBT: f32 = 0.5;
const ON: f32 = 0.05;

/// What shows the designation of a connection point: a text of the block, by its place in the geometry, or an attribute
/// of the reference, with its geometry in the block.
#[derive(Clone)]
pub(super) enum Shown {
    Text(usize),
    Attribute(Geo),
}

/// The designations at a reference, in the order of the lines, and the attributes that show them.
type Reference = (Vec<(String, Shown)>, Vec<usize>);

/// The connection points of a block.
#[derive(Clone, Default)]
pub(super) struct Pins {
    /// In mm of the drawing from the base point of the block, y up.
    pub at: Vec<P>,
    /// Of the first reference.
    pub names: Vec<String>,
    pub shown: Vec<Shown>,
}

/// Box of the largest closed outline.
fn outline(geo: &[Geo]) -> Option<(P, P)> {
    let boxes = geo.iter().filter_map(|g| match g {
        Geo::Poly(pts, true, _) => pts.iter().fold(None, |b: Option<(P, P)>, q| {
            let (a, c) = b.unwrap_or((*q, *q));
            Some((p(a.x.min(q.x), a.y.min(q.y)), p(c.x.max(q.x), c.y.max(q.y))))
        }),
        _ => None,
    });
    let area = |b: &(P, P)| (b.1.x - b.0.x) * (b.1.y - b.0.y);
    boxes.max_by(|a, b| area(a).total_cmp(&area(b)))
}

fn within(q: P, (min, max): (P, P), by: f32) -> bool {
    q.x >= min.x - by && q.x <= max.x + by && q.y >= min.y - by && q.y <= max.y + by
}

/// Whether the element is a text or lies in the box.
fn inside(g: &Geo, b: (P, P)) -> bool {
    let all = |pts: Vec<P>| pts.into_iter().all(|q| within(q, b, ON));
    match g {
        Geo::Styled(g, _) => inside(g, b),
        Geo::Line(p, q, _) => all(vec![*p, *q]),
        Geo::Poly(pts, ..) => all(pts.clone()),
        Geo::Circle(c, r, _) => all(arc_points(*c, *r, 0.0, 360.0)),
        Geo::Arc(c, r, start, sweep, _) => all(arc_points(*c, *r, *start, start + sweep)),
        Geo::Ellipse(c, m, ratio, _) => all(ellipse_points(*c, *m, *ratio, 0.0, std::f32::consts::TAU)),
        Geo::Text { .. } => true,
    }
}

/// The outer end and the middle of a short line that leads out of the box.
fn lead(g: &Geo, outline: (P, P)) -> Option<(P, P)> {
    let (a, b) = match g {
        Geo::Line(a, b, _) => (*a, *b),
        Geo::Poly(pts, false, _) if pts.len() == 2 => (pts[0], pts[1]),
        _ => return None,
    };
    let on = |q: P| within(q, outline, ON) && !within(q, outline, -ON);
    let out = match (on(a) && !within(b, outline, ON), on(b) && !within(a, outline, ON)) {
        (true, _) => b,
        (_, true) => a,
        _ => return None,
    };
    (a.dist(b) <= LONGEST).then(|| (out, (a + b) * 0.5))
}

/// The designation beside `middle`, if there is no doubt about it.
fn designation(middle: P, texts: &[(Shown, P, String)]) -> Option<(String, Shown)> {
    let mut near: Vec<(f32, &(Shown, P, String))> = texts.iter().map(|t| (t.1.dist(middle), t)).collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (distance, (shown, _, name)) = near.first()?;
    let doubt = near.iter().skip(1).take_while(|n| n.0 - distance <= DOUBT).any(|n| n.1 .2 != *name);
    (*distance < NEAR && !doubt).then(|| (name.clone(), shown.clone()))
}

fn text(g: &Geo) -> Option<(P, &str)> {
    match g {
        Geo::Text { pos, text, .. } if !text.trim().is_empty() && !text.trim().contains(char::is_whitespace) => Some((*pos, text.trim())),
        _ => None,
    }
}

/// Finds the connection points of the blocks, gives each reference its designations and takes the attributes that show
/// them; the other attributes go to `rest`.
pub(super) fn find(d: &Drawing, inserts: &mut [Insert], rest: &mut Vec<Entity>) -> HashMap<String, Pins> {
    let mut of_block: HashMap<String, Vec<usize>> = HashMap::new();
    let marks = symbols::marks(inserts);
    for (i, ins) in inserts.iter().enumerate().filter(|i| !marks.contains(&i.1.name)) {
        of_block.entry(ins.name.clone()).or_default().push(i);
    }
    let mut out = HashMap::new();
    for (name, at) in of_block {
        let geo = symbols::geometry(d, &name);
        // An outline with rounded corners is one element here.
        let whole = symbols::whole(d, &name);
        let Some(b) = outline(&whole).filter(|&b| whole.iter().all(|g| inside(g, b) || lead(g, b).is_some())) else { continue };
        let mut leads: Vec<(P, P)> = Vec::new();
        for l in geo.iter().filter_map(|(_, g)| lead(g, b)) {
            if !leads.iter().any(|k| k.0.dist(l.0) < ON) {
                leads.push(l);
            }
        }
        if leads.is_empty() {
            continue;
        }
        let own: Vec<(Shown, P, String)> = geo.iter().enumerate().filter_map(|(i, (_, g))| text(g).map(|t| (Shown::Text(i), t.0, t.1.to_string()))).collect();
        let read: Option<Vec<Reference>> = at.iter().map(|&i| {
            let ins = &inserts[i];
            let mut texts = own.clone();
            let mut of_attribute = Vec::new();
            for (k, a) in ins.free.iter().enumerate() {
                for (_, g) in symbols::attribute(d, ins, a) {
                    if let Some((pos, t)) = text(&g) {
                        of_attribute.push((k, pos));
                        texts.push((Shown::Attribute(g.clone()), pos, t.to_string()));
                    }
                }
            }
            let names: Vec<(String, Shown)> = leads.iter().map(|l| designation(l.1, &texts)).collect::<Option<_>>()?;
            let all: BTreeSet<&str> = names.iter().map(|n| n.0.as_str()).collect();
            if all.len() < names.len() {
                return None;
            }
            let shows = |pos: P| names.iter().any(|n| matches!(&n.1, Shown::Attribute(Geo::Text { pos: q, .. }) if q.dist(pos) < 1e-6));
            let taken = of_attribute.into_iter().filter(|t| shows(t.1)).map(|t| t.0).collect();
            Some((names, taken))
        }).collect();
        let Some(read) = read else { continue };
        for (&i, (names, taken)) in at.iter().zip(&read) {
            let ins = &mut inserts[i];
            ins.pins = names.iter().map(|n| n.0.clone()).collect();
            let mut k = 0;
            ins.free.retain(|_| {
                k += 1;
                !taken.contains(&(k - 1))
            });
        }
        let (names, shown) = read[0].0.iter().cloned().unzip();
        out.insert(name, Pins { at: leads.iter().map(|l| l.0).collect(), names, shown });
    }
    rest.extend(inserts.iter_mut().flat_map(|i| std::mem::take(&mut i.free)));
    out
}
