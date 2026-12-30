//! A component: its drawing, its texts and the connection points the wires give it.

use super::geometry::*;
use super::Content;
use crate::file::{Kind, Object, Point};
use openecraft_import::model::LossKind;
use std::collections::{BTreeSet, HashMap};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    Component,
    Group,
    Image,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pin {
    pub at: Point,
    pub name: String,
    /// The drawing does not say the name.
    pub by_place: bool,
    /// Of a terminal with several levels, from 1.
    pub level: Option<usize>,
    /// The first wire that ends here, then its net.
    pub(super) wire: usize,
    pub net: usize,
}

#[derive(Clone, Debug)]
pub struct Component<'a> {
    pub object: &'a Object,
    pub origin: Origin,
    pub designation: String,
    pub value: String,
    pub symbol: String,
    pub extra: Vec<String>,
    pub id: u32,
    pub parent: u32,
    pub pins: Vec<Pin>,
    /// Texts beside it.
    pub description: Vec<String>,
    pub area: Area,
    lines: Vec<(Point, Point)>,
    contacts: Vec<(String, Point)>,
    texts: Vec<(String, Point)>,
}

/// Without control characters: the library names some symbols with one.
fn clean(s: &str) -> String {
    s.chars().filter(|c| !c.is_ascii_control() || matches!(c, '\t' | '\n' | '\x7f')).collect::<String>().trim().to_owned()
}

/// `-K1`, `A8.1`: one to three capital letters and a number.
pub(super) fn is_designation(s: &str) -> bool {
    let s = s.trim();
    let s = s.strip_prefix('-').unwrap_or(s);
    let number = s.trim_start_matches(|c: char| c.is_ascii_uppercase());
    let mut parts = number.split('.');
    let digits = |p: &str| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit());
    (1..=3).contains(&(s.len() - number.len())) && parts.next().is_some_and(digits) && parts.next().is_none_or(digits) && parts.next().is_none()
}

impl<'a> Component<'a> {
    pub(super) fn new(object: &'a Object, origin: Origin) -> Component<'a> {
        let inside = if origin == Origin::Image { vec![object] } else { object.walk().split_off(1) };
        let mut points: Vec<Point> = inside.iter().filter(|k| !matches!(k.kind, Kind::Text | Kind::Contact)).flat_map(|k| k.points.iter().copied()).collect();
        let data = object.component.as_deref().cloned().unwrap_or_default();
        if points.is_empty() {
            points = data.designation_at;
        }
        let symbol = match origin {
            Origin::Component => clean(data.symbol.split('\r').next().unwrap_or("")),
            Origin::Group => "Group".into(),
            Origin::Image => "Image".into(),
        };
        Component {
            object,
            origin,
            designation: clean(&data.designation),
            value: clean(&data.value),
            symbol,
            extra: data.extra.into_iter().filter(|e| !e.is_empty()).collect(),
            id: data.id,
            parent: data.parent,
            pins: Vec::new(),
            description: Vec::new(),
            area: Area::of(&points),
            lines: inside.iter().flat_map(|k| drawn(k)).collect(),
            contacts: inside.iter().filter(|k| k.kind == Kind::Contact).map(|k| (k.text.clone(), Area::of(&k.points).middle())).collect(),
            texts: inside.iter().filter(|k| k.is_text()).flat_map(|k| words(k)).collect(),
        }
    }

    /// An image no wire ends at is no device.
    pub fn is_device(&self) -> bool {
        self.origin != Origin::Image || !self.pins.is_empty()
    }

    pub fn middle(&self) -> Point {
        self.area.middle()
    }

    /// From its drawing; 1 inside of it.
    pub fn distance(&self, p: Point) -> f64 {
        let nearest = self.lines.iter().map(|l| distance(p, l.0, l.1)).fold(f64::INFINITY, f64::min);
        if self.area.holds(p, 1.0) { nearest.min(1.0) } else { nearest }
    }

    /// `Klemme` in the library, `Klemmen` for one with several levels.
    fn is_clamp(&self) -> bool {
        self.symbol.to_lowercase().contains("klemme")
    }

    fn has_levels(&self) -> bool {
        self.symbol.to_lowercase().contains("klemmen")
    }

    pub fn is_terminal(&self) -> bool {
        let symbol = self.symbol.to_lowercase();
        self.is_clamp() || symbol.starts_with("schraubkl") || symbol.starts_with("klemm")
    }

    /// All wires of one side of a terminal end at the same screw, with several levels each column of it.
    pub(super) fn same_pin(&self, pin: Point, p: Point) -> bool {
        if !self.is_clamp() {
            return length(pin, p) <= 4.0;
        }
        let middle = self.middle().1;
        (pin.1 < middle) == (p.1 < middle) && (!self.has_levels() || (pin.0 - p.0).abs() <= 8.0)
    }

    /// At the top or on the left.
    fn first_side(&self, p: Point) -> bool {
        let m = self.middle();
        if self.is_clamp() {
            return p.1 < m.1;
        }
        let (dx, dy) = (p.0 - m.0, p.1 - m.1);
        let (x, y) = (dx.abs() / self.area.width().max(1.0), dy.abs() / self.area.height().max(1.0));
        if y >= x { dy <= 0.0 } else { dx <= 0.0 }
    }

    /// The designation as a text in the drawing.
    pub(super) fn drawn_designation(&self) -> Option<String> {
        self.texts.iter().map(|t| t.0.trim()).find(|t| is_designation(t)).map(str::to_owned)
    }

    /// Names the connection points; returns how many have a name by their place only.
    fn name_pins(&mut self) -> usize {
        let first: Vec<bool> = self.pins.iter().map(|p| self.first_side(p.at)).collect();
        if self.is_clamp() {
            let column = |p: &Pin| (p.at.0 / 8.0).round_ties_even() as i64;
            let columns: BTreeSet<i64> = self.pins.iter().map(column).collect();
            let levels = self.has_levels();
            for (pin, first) in self.pins.iter_mut().zip(first) {
                let side = if first { "1" } else { "2" };
                pin.level = levels.then(|| columns.range(..=column(pin)).count());
                pin.name = pin.level.map_or(side.into(), |l| format!("{l}.{side}"));
            }
            return 0;
        }
        let by_place = |a: &usize, b: &usize, pins: &[Pin]| pins[*a].at.partial_cmp(&pins[*b].at).unwrap_or(std::cmp::Ordering::Equal);
        let mut order: Vec<usize> = (0..self.pins.len()).collect();
        order.sort_by(|a, b| by_place(a, b, &self.pins));
        // The contacts first, then the texts short enough for a name.
        let short = |t: &str| (1..=8).contains(&t.trim().chars().count());
        let mut names: Vec<Option<(&str, Point, f64)>> = self.contacts.iter().map(|c| Some((c.0.trim(), c.1, 0.0))).collect();
        names.extend(self.texts.iter().filter(|t| short(&t.0)).map(|t| Some((t.0.trim(), t.1, 5.0))));
        for &i in &order {
            let at = self.pins[i].at;
            let nearest = names.iter().enumerate().filter_map(|(k, n)| n.map(|n| (length(at, n.1) + n.2, k))).min_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((_, k)) = nearest.filter(|n| n.0 <= 90.0) {
                self.pins[i].name = names[k].take().map(|n| n.0.to_owned()).unwrap_or_default();
            }
        }
        let (mut left, second): (Vec<usize>, Vec<usize>) = order.into_iter().filter(|&i| self.pins[i].name.is_empty()).partition(|&i| first[i]);
        left.extend(second);
        for (k, &i) in left.iter().enumerate() {
            self.pins[i].name = (k + 1).to_string();
            self.pins[i].by_place = true;
        }
        let mut seen: HashMap<String, usize> = HashMap::new();
        for pin in &mut self.pins {
            pin.name = clean(&pin.name.split_whitespace().collect::<Vec<_>>().join(" "));
            let n = seen.entry(pin.name.clone()).or_default();
            *n += 1;
            if *n > 1 {
                pin.name = format!("{}.{n}", pin.name);
            }
        }
        left.len()
    }
}

/// The words of a text in a component, each with its place: `PE L N` at a row of points names three of them.
fn words(o: &Object) -> Vec<(String, Point)> {
    let mut words = Vec::new();
    let mut start = None;
    for (i, c) in o.text.chars().chain([' ']).enumerate() {
        match (c.is_whitespace(), start) {
            (false, None) => start = Some(i),
            (true, Some(s)) => {
                words.push((s, o.text.chars().skip(s).take(i - s).collect::<String>()));
                start = None;
            }
            _ => {}
        }
    }
    // Strokes between the names.
    words.retain(|w| w.1 != "I" && w.1 != "|");
    if words.len() <= 1 || words.len() > 12 || o.text.contains('\n') {
        return vec![(o.text.clone(), Area::of(&o.points).middle())];
    }
    let (a, b, d) = (o.points[0], o.points[1], o.points[3]);
    let n = o.text.chars().count() as f64;
    let place = |s: usize, w: &str| {
        let f = (s as f64 + w.chars().count() as f64 / 2.0) / n;
        (a.0 + (b.0 - a.0) * f + (d.0 - a.0) / 2.0, a.1 + (b.1 - a.1) * f + (d.1 - a.1) / 2.0)
    };
    words.into_iter().map(|(s, w)| (place(s, &w), w)).map(|(p, w)| (w, p)).collect()
}

pub(super) fn name_pins(content: &mut Content) {
    let mut unnamed = Vec::new();
    for c in content.components.iter_mut().filter(|c| c.is_device()) {
        if c.name_pins() > 0 && c.origin != Origin::Group {
            let name = if c.designation.is_empty() { &c.symbol } else { &c.designation };
            let pins: Vec<&str> = c.pins.iter().filter(|p| p.by_place).map(|p| p.name.as_str()).collect();
            unnamed.push(format!("{name}: {}", pins.join(", ")));
        }
    }
    for place in unnamed {
        content.find(LossKind::Different, "device whose connection points have no name in the drawing, numbered by their place", place);
    }
}
