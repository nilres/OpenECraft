//! The graphics of the parts, drawn anew after ISO 1219-1 and IEC 60617.
//!
//! The graphics of the file are not taken over: only its connection points, its extent, the class of the part and the
//! names of its layers are read, which say how a valve is operated.

mod electric;
mod fluid;

use crate::file::{bounds, Circuit, Connector, Object, Point, Symbol};
use crate::ways::Position;
use openecraft_core::symbols::Anchor;

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum End {
    None,
    Arrow,
    /// A stroke across: blocked.
    Bar,
}

/// In the units of the file, y downwards.
pub(crate) enum Stroke {
    Line { a: Point, b: Point, end: End, dashed: bool },
    Path { points: Vec<Point>, filled: bool },
    Rect { a: Point, b: Point },
    Circle { center: Point, radius: f64, filled: bool },
    /// `at` lies on the baseline.
    Text { at: Point, text: String, height: f64, anchor: Anchor },
}

#[derive(Default)]
struct Pen(Vec<Stroke>);

impl Pen {
    fn line(&mut self, a: Point, b: Point) {
        self.0.push(Stroke::Line { a, b, end: End::None, dashed: false });
    }

    fn dashed(&mut self, a: Point, b: Point) {
        self.0.push(Stroke::Line { a, b, end: End::None, dashed: true });
    }

    fn ending(&mut self, a: Point, b: Point, end: End) {
        self.0.push(Stroke::Line { a, b, end, dashed: false });
    }

    fn arrow(&mut self, a: Point, b: Point) {
        self.ending(a, b, End::Arrow);
    }

    fn path(&mut self, points: impl Into<Vec<Point>>) {
        self.0.push(Stroke::Path { points: points.into(), filled: false });
    }

    fn area(&mut self, points: impl Into<Vec<Point>>, filled: bool) {
        self.0.push(Stroke::Path { points: points.into(), filled });
    }

    fn rect(&mut self, a: Point, b: Point) {
        self.0.push(Stroke::Rect { a, b });
    }

    fn circle(&mut self, center: Point, radius: f64) {
        self.dot(center, radius, false);
    }

    fn dot(&mut self, center: Point, radius: f64, filled: bool) {
        self.0.push(Stroke::Circle { center, radius, filled });
    }

    fn text(&mut self, at: Point, text: &str, height: f64, anchor: Anchor) {
        self.0.push(Stroke::Text { at, text: text.into(), height, anchor });
    }

    fn centered(&mut self, x: f64, y: f64, text: &str, height: f64) {
        self.text((x, y), text, height, Anchor::Center);
    }

    fn spring(&mut self, a: f64, y: f64, b: f64, height: f64) {
        let tooth = |i: i32| (a + (b - a) * f64::from(i) / 6.0, y + if i == 0 || i == 6 { 0.0 } else if i % 2 == 1 { height } else { -height });
        self.path((0..=6).map(tooth).collect::<Vec<_>>());
    }

    /// From a connection point straight to a circle around `center`.
    fn lead(&mut self, p: Point, center: Point, r: f64) {
        let (dx, dy) = (p.0 - center.0, p.1 - center.1);
        let across = |d: f64| (r * r - d * d).sqrt();
        if dx.hypot(dy) <= r {
        } else if dx.abs() < r * 0.95 {
            self.line(p, (p.0, center.1 + across(dx).copysign(dy)));
        } else if dy.abs() < r * 0.95 {
            self.line(p, (center.0 + across(dy).copysign(dx), p.1));
        } else {
            let y = center.1 + (0.7 * r).copysign(dy);
            self.line(p, (p.0, y));
            self.line((p.0, y), (center.0 + across(y - center.1).copysign(dx), y));
        }
    }

    /// From the connection points straight to a box.
    fn stubs(&mut self, pins: &[Connector], (a, b): Extent) {
        for p in pins.iter().map(|c| c.at) {
            if p.1 >= b.1 {
                self.line(p, (p.0, b.1));
            } else if p.1 <= a.1 {
                self.line(p, (p.0, a.1));
            } else if p.0 <= a.0 {
                self.line(p, (a.0, p.1));
            } else if p.0 >= b.0 {
                self.line(p, (b.0, p.1));
            }
        }
    }

    /// Each connection point hangs on the graphic: one without a line gets one to the next point drawn.
    fn reach(&mut self, pins: &[Connector], extent: Extent) {
        let mut drawn: Vec<Point> = Vec::new();
        for s in &self.0 {
            match s {
                Stroke::Line { a, b, .. } => drawn.extend([*a, *b]),
                Stroke::Path { points, .. } => drawn.extend(points),
                Stroke::Rect { a, b } => {
                    let part = |a: f64, b: f64, i: i32| a + (b - a) * f64::from(i) / 8.0;
                    drawn.extend((0..=8).flat_map(|i| [(part(a.0, b.0, i), a.1), (part(a.0, b.0, i), b.1), (a.0, part(a.1, b.1, i)), (b.0, part(a.1, b.1, i))]));
                }
                Stroke::Circle { center, radius, .. } => drawn.extend((0..16).map(|i| {
                    let (sin, cos) = (f64::from(i) * std::f64::consts::PI / 8.0).sin_cos();
                    (center.0 + radius * cos, center.1 + radius * sin)
                })),
                Stroke::Text { .. } => {}
            }
        }
        let c = middle(extent);
        for p in pins.iter().map(|c| c.at) {
            if drawn.iter().any(|q| (q.0 - p.0).abs() + (q.1 - p.1).abs() < 1.0) {
                continue;
            }
            let Some(&to) = drawn.iter().min_by(|q, r| gap(**q, p).total_cmp(&gap(**r, p))) else { return };
            let bend = if (p.0 - c.0).abs() >= (p.1 - c.1).abs() { (to.0, p.1) } else { (p.0, to.1) };
            if (to.0 - p.0).abs() < 1.0 || (to.1 - p.1).abs() < 1.0 {
                self.line(p, to);
            } else {
                self.line(p, bend);
                self.line(bend, to);
            }
        }
    }
}

type Extent = (Point, Point);

fn gap(a: Point, b: Point) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

fn middle((a, b): Extent) -> Point {
    ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0)
}

/// Half the shorter side.
fn half((a, b): Extent) -> f64 {
    (b.0 - a.0).min(b.1 - a.1) / 2.0
}

/// Coordinates along the line from one connection point to another, and across it.
struct Axis {
    middle: Point,
    along: Point,
    half: f64,
}

impl Axis {
    fn new(a: Point, b: Point) -> Axis {
        let length = Some(gap(a, b)).filter(|l| *l > 0.0).unwrap_or(1.0);
        Axis { middle: middle((a, b)), along: ((b.0 - a.0) / length, (b.1 - a.1) / length), half: length / 2.0 }
    }

    fn at(&self, u: f64, v: f64) -> Point {
        (self.middle.0 + u * self.along.0 - v * self.along.1, self.middle.1 + u * self.along.1 + v * self.along.0)
    }

    fn on(&self, u: f64) -> Point {
        self.at(u, 0.0)
    }
}

/// What a drawing is made from.
struct Subject<'a, 'b> {
    o: Object<'a>,
    /// The class of the symbol library, such as `make-contact`.
    class: &'b str,
    /// The last part of its reference.
    name: &'a str,
    symbol: &'b Symbol<'a>,
    pins: Vec<Connector<'a>>,
    extent: Extent,
}

impl<'a> Subject<'a, '_> {
    fn electric(&self) -> Vec<Connector<'a>> {
        self.pins.iter().copied().filter(|p| p.is_electric()).collect()
    }
}

pub(crate) fn draw(o: Object, class: &str, symbol: &Symbol, positions: &[Position]) -> Vec<Stroke> {
    let all = symbol.connectors();
    let pins = all.iter().copied().filter(|c| c.is_fluid() || matches!(c.kind(), "electric" | "digital")).collect();
    let reference = o.reference();
    let s = Subject { o, class, name: reference.rsplit('.').next().unwrap_or(""), symbol, pins, extent: symbol.extent() };
    let mut pen = Pen::default();
    let drawn = if o.e.name == "terminal" {
        let c = middle(s.extent);
        pen.circle(c, 3.0);
        s.pins.iter().for_each(|p| pen.lead(p.at, c, 3.0));
        true
    } else if reference.starts_with("Digital.") {
        electric::logic(&mut pen, &s)
    } else if reference.starts_with("ET.") && electric::special(&mut pen, &s) {
        true
    } else {
        fluid::draw(&mut pen, &s, positions) || electric::draw(&mut pen, &s)
    };
    if !drawn {
        pen.0.clear();
        labelled(&mut pen, &s);
    }
    // A shaft begins at the symbol too.
    let reached: Vec<Connector> = s.pins.iter().copied().chain(all.into_iter().filter(|c| c.kind() == "rotational")).collect();
    pen.reach(&reached, s.extent);
    pen.0
}

/// Signs of IEC 60617 for blocks without a drawing of their own.
const SIGNS: [(&str, &str); 27] = [
    ("ControllerPID", "PID"), ("ControllerPT1", "PT1"), ("ControllerPT2", "PT2"), ("ControllerGain", "K"), ("ControllerIntegrator", "∫"),
    ("ControllerDerivator", "d/dt"), ("ControllerHysteresis", "Hyst"), ("ControllerS", "S"), ("Add3Amplifier", "Σ"), ("DifferentialAmplifier", "Δ"),
    ("PropAmplifier", "▶"), ("GrafcetPLC", "PLC"), ("GrafcetIO", "PLC"), ("SetPointGenerator", "w"), ("PulseWidthGenerator", "PWM"),
    ("DC_DC_Transformer", "=/="), ("SignalConverter", "U/I"), ("PositionSensor", "s"), ("PositionTransmitter", "s"), ("PressureSensor", "p"),
    ("FlowSensor", "Q"), ("Flowmeter", "Q"), ("PressureSwitch", "p"), ("Heater", "+θ"), ("Cooler", "−θ"), ("ConveyorModule", "M"), ("PneumaticCounter", "Z"),
];

/// A box with the sign of its function, or empty; never with a name.
fn labelled(pen: &mut Pen, s: &Subject) {
    let sign = SIGNS.iter().find(|(n, _)| s.name.contains(n)).map_or(if s.name.contains("Timer") { "t" } else { "" }, |x| x.1);
    let (mut a, mut b) = s.extent;
    if let Some((p, q)) = bounds(&s.pins.iter().map(|p| p.at).collect::<Vec<_>>()).filter(|_| s.pins.len() >= 2) {
        // Between the connection points.
        (a, b) = ((a.0.max(p.0 + 4.0), a.1.max(p.1 + 4.0)), (b.0.min(q.0 - 4.0), b.1.min(q.1 - 4.0)));
        let c = middle((p, q));
        if b.0 - a.0 < 16.0 {
            (a.0, b.0) = (c.0 - 12.0, c.0 + 12.0);
        }
        if b.1 - a.1 < 16.0 {
            (a.1, b.1) = (c.1 - 8.0, c.1 + 8.0);
        }
    }
    let c = middle((a, b));
    if b.0 - a.0 < 12.0 {
        (a.0, b.0) = (c.0 - 6.0, c.0 + 6.0);
    }
    if b.1 - a.1 < 12.0 {
        (a.1, b.1) = (c.1 - 6.0, c.1 + 6.0);
    }
    pen.rect(a, b);
    if !sign.is_empty() {
        let height = f64::max(7f64.min((b.1 - a.1) * 0.5).min((b.0 - a.0) / sign.chars().count() as f64 * 1.6), 4.0);
        pen.centered(c.0, c.1 + height * 0.4, sign, height);
    }
    pen.stubs(&s.pins, (a, b));
}

/// The name shown at a potential.
pub(crate) fn shown_potential<'a>(o: Object<'a>) -> Option<&'a str> {
    let shown = |a: &&&'a openecraft_base::xml::Element| a.attr("name") == Some("^#pot") && a.attr("display-ref").is_some_and(|r| !r.is_empty());
    o.attributes().iter().filter(shown).filter_map(|a| a.attr("value")).map(str::trim).find(|v| !v.is_empty())
}

/// The name of a potential by its value, such as `24V`.
pub(crate) fn potential_value(o: Object) -> String {
    if let Some(e) = o.values().find(|e| e.attr("ident") == Some("pot")) {
        let value = e.attr("value").unwrap_or("").trim();
        if !value.is_empty() {
            return format!("{value}{}", e.attr("unit").map(str::trim).filter(|u| !u.is_empty()).unwrap_or("V"));
        }
    }
    let reference = o.reference();
    if reference.contains("0V") || reference.contains("Ground") { "0V".into() } else { reference.rsplit('.').next().unwrap_or("").into() }
}

/// The text boxes by their name.
pub(crate) fn text_boxes<'a>(c: &Circuit<'a>) -> std::collections::HashMap<&'a str, Object<'a>> {
    c.named("text-box").map(|o| (o.id(), o)).filter(|t| !t.0.is_empty()).collect()
}
