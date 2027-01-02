//! Symbol variants as definitions, and texts.

use super::{r2, Import, LAYOUT};
use crate::graphics::{Dash, Item, Text};
use crate::project::SymbolRef;
use crate::symbols::{Shape, Variant};
use openecraft_core::symbols::{Anchor, ContactKind, PlcChannelDef, PlcPoint};
use openecraft_import::model::{self, Definition, Function, Graphic, LossKind, Point, Values};
use serde_json::json;
use std::f64::consts::TAU;

/// Height of the capitals to that of a text.
pub(crate) const CAPITALS: f64 = 0.8975;
/// Height of the line of a text to its height, and how much of that is above and below the baseline.
const LINE: f64 = 1.5;
const BELOW: f64 = LINE * (1.0 - 2049.0 / 2472.0);
const ABOVE: f64 = LINE - BELOW;
/// Width of lines without one.
pub(super) const WIDTH: f64 = 0.25;

/// What a symbol stands for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Role {
    Terminal,
    Main,
    /// A main function with an image of its contacts.
    Coil,
    Contact(ContactKind),
    Auxiliary,
    Interruption,
    Junction,
    Graphic,
    /// A box around a device.
    Box,
    /// A channel of a controller and its connection point with the signal.
    Channel(Option<PlcPoint>, Option<usize>),
}

/// What a definition is made of.
#[derive(Clone, Debug)]
pub(super) struct Wanted {
    pub symbol: SymbolRef,
    /// By how much the page shows it smaller.
    pub scale: f64,
    pub role: Role,
    pub pins: usize,
    /// Connection points that are one potential; `None`: as the role says.
    pub joined: Option<Vec<Vec<usize>>>,
    pub frame: Option<[f64; 4]>,
    pub show_tag: Option<bool>,
}

/// How far the baseline of a text is above its point, in heights of the text.
pub(crate) fn to_baseline(vertical: &str) -> f64 {
    match vertical {
        "Top" => -ABOVE,
        "Middle" => LINE / 2.0 - ABOVE,
        _ => BELOW,
    }
}

/// Where the baseline of a text begins, y up, and how the block of its lines lies to it.
fn baseline(t: &Text, height: f64) -> ((f64, f64), &'static str) {
    let (dx, dy, vertical) = match t.anchor {
        1..=3 => (0.0, to_baseline("Top") * height, "Top"),
        4..=6 => (0.0, to_baseline("Middle") * height, "Middle"),
        7..=9 => (0.0, to_baseline("Bottom") * height, "Bottom"),
        // The first line stands below the point.
        13..=15 => (if t.anchor == 13 { -5.0 } else { 0.0 }, -(1.09 + 0.33 * height), "Top"),
        _ => (0.0, 0.0, "Top"),
    };
    let (sin, cos) = t.angle.sin_cos();
    ((t.pos.0 + dx * cos - dy * sin, t.pos.1 + dx * sin + dy * cos), vertical)
}

/// How far a block of lines reaches above and below its point.
pub(super) fn extent(anchor: i64, height: f64, lines: usize) -> (f64, f64) {
    let all = LINE * height * lines as f64;
    match anchor {
        4..=6 => (all / 2.0, all / 2.0),
        7..=9 => (all, 0.0),
        10..=12 if lines > 0 => (ABOVE * height, all - ABOVE * height),
        _ => (0.0, all),
    }
}

fn anchor(anchor: i64) -> Anchor {
    match anchor {
        1..=15 if anchor % 3 == 2 => Anchor::Center,
        1..=15 if anchor % 3 == 0 => Anchor::Right,
        _ => Anchor::Left,
    }
}

fn degrees(angle: f64) -> f64 {
    r2(angle.to_degrees().rem_euclid(360.0)) % 360.0
}

/// Points along an arc.
pub(super) fn arc(center: (f64, f64), radius: f64, from: f64, to: f64) -> Vec<(f64, f64)> {
    let span = to - from;
    let steps = ((span / (TAU / 48.0)).ceil() as u32).max(6);
    (0..=steps).map(|k| (from + span * f64::from(k) / f64::from(steps)).sin_cos()).map(|(sin, cos)| (center.0 + radius * cos, center.1 + radius * sin)).collect()
}

impl Import<'_> {
    /// The height of texts: some projects show all of them larger.
    pub(super) fn enlarged(&self) -> f64 {
        let old = self.project.info.get("10043").and_then(|v| v.split('.').next()?.trim().parse::<u32>().ok()).is_some_and(|v| v < 2000);
        let larger = self.settings.get("GedViewer.TypeFontCreation").is_some_and(|v| v == "0");
        if old && larger { 2472.0 / 2048.0 } else { 1.0 }
    }

    /// A text on a sheet of this height.
    pub(super) fn text(&self, t: &Text, sheet: f64) -> model::Text {
        let height = t.height * self.enlarged();
        let (at, vertical) = baseline(t, height);
        model::Text {
            at: (r2(at.0), r2(sheet - at.1)),
            text: t.text.clone(),
            size: r2(height * CAPITALS),
            angle: degrees(t.angle),
            anchor: Some(anchor(t.anchor)),
            vertical: vertical.into(),
            color: t.color,
            bold: t.bold,
            italic: t.italic,
            ..Default::default()
        }
    }

    /// By how much a page shows symbols and the texts of functions smaller. On the layout of a panel only the devices are.
    pub(super) fn drawn_scale(&self, page: Option<u32>) -> f64 {
        page.and_then(|id| self.project.pages.get(id)).filter(|p| p.kind != Some(LAYOUT)).map_or(1.0, |p| p.scale)
    }

    /// The drawing of a variant around its insertion point, y down.
    fn graphics_of(&self, v: Variant, scale: f64) -> Vec<Graphic> {
        let down = |p: (f64, f64)| (r2(p.0), r2(-p.1));
        let mut out = Vec::new();
        for r in self.libraries.drawing(v).0 {
            let Some(item) = r.props.as_deref().and_then(|p| self.graphics.item(r.class, p)) else { continue };
            let (shape, style) = match item.moved((0.0, 0.0), scale) {
                Item::Shape(shape, style) => (shape, style),
                Item::Text(t) => {
                    let t = self.text(&t, 0.0);
                    out.push(Graphic::Text { at: t.at, text: t.text, size: t.size, angle: t.angle, anchor: t.anchor, color: t.color });
                    continue;
                }
                Item::Picture(..) => continue,
            };
            if matches!(&shape, Shape::Line([a, b]) if a == b) {
                continue;
            }
            let path = |points: Vec<Point>, closed| Graphic::Path { points: points.into_iter().map(down).collect(), closed, filled: style.filled, dashed: style.dash != Dash::None, width: style.width.unwrap_or(WIDTH), color: style.color };
            out.push(match shape {
                Shape::Line(l) => path(l.to_vec(), false),
                Shape::Path(points, closed) => path(points, closed),
                Shape::Arc { center, radius, from, to } if from == to => Graphic::Circle { center: down(center), radius: r2(radius), filled: style.filled, color: style.color },
                Shape::Arc { center, radius, from, to } => path(arc(center, radius, from, to), false),
            });
        }
        out
    }

    /// The variant and the places of its connection points, if it has enough of them for a function with this number.
    pub(super) fn variant(&self, symbol: SymbolRef) -> Option<(Variant, Vec<(f64, f64)>)> {
        symbol.symbol?;
        let v = self.libraries.variant(symbol)?;
        Some((v, self.libraries.pins(v).into_iter().map(|p| (r2(p.pos.0), r2(-p.pos.1))).collect()))
    }

    /// The key of the definition of a symbol; one that cannot be found or has too few connection points gets another graphic.
    pub(super) fn definition(&mut self, wanted: &Wanted) -> String {
        let n = wanted.pins;
        let drawn = self.variant(wanted.symbol).filter(|(_, at)| at.len() >= n && (0..n).all(|i| !at[..i].contains(&at[i])));
        let content = format!("{:?} {wanted:?}", drawn.as_ref().map(|d| d.0));
        if let Some(key) = self.keys.get(&content) {
            return key.clone();
        }
        let key = format!("eplan_{}", self.keys.len() + 1);
        let mut d = Definition { key: key.clone(), show_tag: wanted.show_tag, ..Default::default() };
        d.function = match wanted.role {
            Role::Terminal => Function::Terminal,
            Role::Main => Function::Main,
            Role::Coil => Function::Coil,
            Role::Contact(kind) => Function::Contact(kind),
            Role::Auxiliary => Function::Auxiliary,
            Role::Interruption => Function::Interruption,
            Role::Junction => Function::Junction,
            Role::Graphic => Function::Graphic,
            Role::Box => Function::BlackBox,
            Role::Channel(..) => Function::Plc,
        };
        let pin = |(i, at): (usize, (f64, f64))| model::Pin { name: (i + 1).to_string(), at, port: None };
        if let Some((v, at)) = &drawn {
            let library = self.libraries.all[v.library].name.trim_end_matches(".sdb");
            d.name = format!("{} ({library}, variant {})", self.libraries.name(*v), wanted.symbol.variant.unwrap_or_default());
            d.graphics = self.graphics_of(*v, wanted.scale);
            d.pins = at[..n].iter().map(|p| (r2(p.0 / wanted.scale), r2(p.1 / wanted.scale))).enumerate().map(pin).collect();
            let s = wanted.symbol;
            d.source = Values::from([("eplan".into(), json!({ "library": library, "symbol": [s.library, s.symbol, s.variant] }))]);
        } else {
            d.name = format!("EPLAN replacement symbol ({n} connection points)");
            d.replacement = true;
            d.pins = (0..n).map(|i| (4.0 * i as f64, 0.0)).enumerate().map(pin).collect();
            let right = 4.0 * n.saturating_sub(1) as f64 + 1.5;
            d.graphics = vec![Graphic::Path { points: vec![(-1.5, -1.5), (right, -1.5), (right, 3.0), (-1.5, 3.0)], closed: true, filled: false, dashed: true, width: WIDTH, color: None }];
        }
        if let Some([x0, y0, x1, y1]) = wanted.frame.map(|f| f.map(r2)) {
            if x0 == x1 || y0 == y1 {
                d.graphics = vec![Graphic::Path { points: vec![(x0, r2(-y0)), (x1, r2(-y1))], closed: false, filled: false, dashed: false, width: WIDTH, color: None }];
            } else {
                d.graphics.push(Graphic::Path { points: vec![(x0, -y0), (x1, -y0), (x1, -y1), (x0, -y1)], closed: true, filled: false, dashed: true, width: WIDTH, color: None });
            }
        }
        if let Role::Channel(point, signal) = wanted.role {
            d.plc_point = point;
            // With a table of channels the connection points keep their names.
            d.plc_channels = vec![PlcChannelDef {
                key: "K1".into(),
                input: point.map(PlcPoint::input),
                analog: matches!(point, Some(PlcPoint::AnalogInput | PlcPoint::AnalogOutput)),
                pins: (0..n).collect(),
                signal_pin: signal.filter(|&i| i < n).or((n == 1).then_some(0)),
                ..Default::default()
            }];
        }
        d.bridges = match &wanted.joined {
            Some(groups) => groups.iter().flat_map(|g| g[1..].iter().map(|&i| (g[0], i))).filter(|&(a, b)| a < n && b < n).collect(),
            None if matches!(wanted.role, Role::Terminal | Role::Junction) => (1..n).map(|i| (0, i)).collect(),
            None => Vec::new(),
        };
        let lost = wanted.joined.as_ref().map_or(0, |g| g.iter().map(|g| g.len() - 1).sum::<usize>()) - if wanted.joined.is_some() { d.bridges.len() } else { 0 };
        self.find_some(LossKind::Missing, "connection between points the symbol of a terminal does not have", lost, d.name.clone());
        self.keys.insert(content, key.clone());
        self.out.definitions.insert(key.clone(), d);
        key
    }
}
