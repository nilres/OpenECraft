//! Electrical and digital parts after IEC 60617.

use super::{gap, half, middle, potential_value, shown_potential, Axis, Pen, Subject};
use crate::file::{Connector, Point};
use openecraft_core::symbols::Anchor;
use std::f64::consts::PI;

/// Rotating machines and what stands in their circle.
const MACHINES: [(&str, &[&str]); 11] = [
    ("Synchronous", &["MS", "3~"]), ("SquirrelCage", &["M", "3~"]), ("ThreePhaseAlternator", &["G", "3~"]), ("DC_Motor", &["M", "="]),
    ("DCMotor", &["M", "="]), ("UniversalMotor", &["M", "1~"]), ("CapacitorMotor", &["M", "1~"]), ("EngineTestBench", &["G"]),
    ("LinearSolenoid", &["M"]), ("Generator", &["G"]), ("Motor", &["M"]),
];

const METERS: [(&str, &str); 8] = [
    ("Voltmeter", "V"), ("AmpereMeter", "A"), ("PowerFactorMeter", "cos φ"), ("WattMeter", "W"), ("OhmMeter", "Ω"), ("Stopwatch", "t"),
    ("FrequencyMeter", "Hz"), ("Tachometer", "n"),
];

/// The first that fits says the sign and whether the output is negated.
const LOGIC: [(&str, &str, bool); 43] = [
    ("NAND", "&", true), ("NOR", "≥1", true), ("XOR", "=1", false), ("Xor", "=1", false), ("AND", "&", false), ("And", "&", false),
    ("OR", "≥1", false), ("Or", "≥1", false), ("Nand", "&", true), ("Nor", "≥1", true), ("Inverter", "1", true), ("Not", "1", true),
    ("SchmittTriggerInverting", "1", true), ("SwitchOnOffDelay", "TONOF", false), ("SwitchSaveOnDelay", "TONR", false),
    ("SwitchOnDelay", "TON", false), ("SwitchOffDelay", "TOF", false), ("WipingRelay", "TP", false), ("SelfMaintainingRelay", "RS", false),
    ("ImpulseRelay", "T", false), ("ImpulseGenerator", "G", false), ("ForAndBackCounter", "CTUD", false), ("TimeSwitch", "TS", false),
    ("BufferD", "D", false), ("Lo", "0", false), ("Hi", "1", false), ("RS_Flipflop", "RS", false), ("Synchronous_RS", "RS", false),
    ("D_Flipflop", "D", false), ("JK", "JK", false), ("T_Flipflop", "T", false), ("Monoflop", "MF", false), ("CTR4", "CTR4", false),
    ("ShiftRegister", "SRG8", false), ("HalfAdder", "Σ", false), ("FullAdder", "Σ", false), ("SevenSegment", "8", false),
    ("HEX_switch", "HEX", false), ("IC06_74HC74", "D", false), ("IC06_74HC109", "JK", false), ("Logobox", "PLC", false),
    ("Switch", "I", false), ("OutputQ", "Q", false),
];

/// Parts known by their reference, whatever their class is.
pub(super) fn special(pen: &mut Pen, s: &Subject) -> bool {
    let (reference, name) = (s.o.reference(), s.name);
    let el = s.electric();
    if reference.starts_with("ET.Source.") && matches!(name, "L1" | "L2" | "L3" | "N" | "PE") {
        return potential(pen, s, name);
    }
    if reference.starts_with("ET.Switch.") && (name.contains("CircuitBreaker") || name.contains("MotorProtection")) {
        return poles(pen, &el, reference);
    }
    if let Some((_, lines)) = MACHINES.iter().find(|m| name.contains(m.0)) {
        circle(pen, s, lines, 0.75);
        return true;
    }
    if let Some((_, sign)) = METERS.iter().find(|m| name.starts_with(m.0)) {
        circle(pen, s, &[sign], 0.6);
        return true;
    }
    if name.starts_with("AC_DC_Transformer") {
        converter(pen, s, &el);
        return true;
    }
    if name == "Transformer" {
        transformer(pen, s, &el);
        return true;
    }
    if name.starts_with("Inductor") {
        return inductor(pen, &el);
    }
    if ["ZDiode", "Thyristor", "Photodiode"].iter().any(|n| name.starts_with(n)) {
        return diode(pen, &el, name);
    }
    if name.starts_with("OpAmp") {
        return amplifier(pen, s, &el);
    }
    if name.starts_with("IndicatorLight") || name.starts_with("BlinkingIndicator") {
        return lamp(pen, &s.pins);
    }
    if reference.starts_with("ET.Misc.DistributorPlate") || matches!(name, "MultiPin" | "ProtectiveContactSocket") {
        el.iter().for_each(|p| pen.circle(p.at, 2.5));
        return !el.is_empty();
    }
    false
}

/// The rest by reference and class.
pub(super) fn draw(pen: &mut Pen, s: &Subject) -> bool {
    let (reference, name) = (s.o.reference(), s.name);
    if reference.starts_with("ET.Source.Pot") || reference.starts_with("ET.Source.Ground") {
        return potential(pen, s, &shown_potential(s.o).map_or_else(|| potential_value(s.o), str::to_string));
    }
    match s.class {
        "make-contact" | "break-contact" | "changeover-contact" | "contact-manual" | "proximity-switch" => {
            return contact(pen, &s.pins, reference.contains("Break") || s.class == "break-contact", s.class == "contact-manual")
        }
        "solenoid-coil" | "solenoid-valve-coil" | "solenoid-coil-clpc" => return coil(pen, &s.pins, s.class != "solenoid-coil"),
        "indicator-light" => return lamp(pen, &s.pins),
        _ => {}
    }
    if !reference.starts_with("ET.") {
        return false;
    }
    let el = s.electric();
    if ["Resistor", "Potentiometer", "Capacitor", "Diode", "LED", "Fuse", "ConstantVoltage"].iter().any(|n| name.starts_with(n)) {
        return two_pole(pen, &el, name);
    }
    if reference.starts_with("ET.Semiconductor.") && (name.starts_with("NPN") || name.starts_with("PNP")) {
        return transistor(pen, &el, name.starts_with("PNP"));
    }
    if name.starts_with("WaveformGenerator") || name.starts_with("Oscilloscope") {
        return wave(pen, s, &el);
    }
    false
}

/// The connection points from top to bottom.
fn ordered(pins: &[Connector]) -> Vec<Point> {
    let mut all: Vec<Point> = pins.iter().map(|p| p.at).collect();
    all.sort_by(|a, b| a.1.total_cmp(&b.1));
    all
}

fn contact(pen: &mut Pen, pins: &[Connector], opens: bool, manual: bool) -> bool {
    let all = ordered(pins);
    let [top, others @ .., bottom] = all.as_slice() else { return false };
    let (upper, lower) = (top.1 + (bottom.1 - top.1) * 0.35, top.1 + (bottom.1 - top.1) * 0.65);
    pen.line(*top, (top.0, upper));
    pen.line(*bottom, (bottom.0, lower));
    if opens {
        pen.line((top.0, upper), (top.0 + 6.0, upper));
        pen.line((bottom.0, lower), (top.0 + 7.0, upper - 2.0));
    } else {
        pen.line((bottom.0, lower), (bottom.0 - 7.0, upper - 1.0));
    }
    others.iter().for_each(|p| pen.line(*p, (p.0, upper)));
    if manual {
        let y = (upper + lower) / 2.0;
        pen.dashed((bottom.0 - 4.0, y), (bottom.0 - 12.0, y));
        pen.line((bottom.0 - 12.0, y - 4.0), (bottom.0 - 12.0, y + 4.0));
    }
    true
}

fn coil(pen: &mut Pen, pins: &[Connector], valve: bool) -> bool {
    let all = ordered(pins);
    let [top, .., bottom] = all.as_slice() else { return false };
    let (x, y) = (top.0, (top.1 + bottom.1) / 2.0);
    pen.rect((x - 8.0, y - 5.0), (x + 8.0, y + 5.0));
    if valve {
        pen.line((x - 8.0, y + 5.0), (x + 8.0, y - 5.0));
    }
    pen.line(*top, (x, y - 5.0));
    pen.line(*bottom, (bottom.0, y + 5.0));
    true
}

fn lamp(pen: &mut Pen, pins: &[Connector]) -> bool {
    let all = ordered(pins);
    let [top, others @ .., bottom] = all.as_slice() else { return false };
    let c = (top.0, (top.1 + bottom.1) / 2.0);
    pen.circle(c, 6.0);
    pen.line((c.0 - 4.2, c.1 - 4.2), (c.0 + 4.2, c.1 + 4.2));
    pen.line((c.0 - 4.2, c.1 + 4.2), (c.0 + 4.2, c.1 - 4.2));
    pen.line(*top, (c.0, c.1 - 6.0));
    pen.line(*bottom, (bottom.0, c.1 + 6.0));
    others.iter().for_each(|p| pen.lead(*p, c, 6.0));
    true
}

/// A stroke away from the connection point, across it a bar with the name; lying if the part lies.
fn potential(pen: &mut Pen, s: &Subject, name: &str) -> bool {
    const HEIGHT: f64 = 8.0;
    let Some(p) = s.pins.first().map(|p| p.at) else { return false };
    let ((a, b), c) = (s.extent, middle(s.extent));
    if b.0 - a.0 > b.1 - a.1 + 2.0 && (p.0 - c.0).abs() > 2.0 {
        let left = p.0 > c.0;
        let x = if left { p.0 - 8.0 } else { p.0 + 8.0 };
        pen.line(p, (x, p.1));
        pen.line((x, p.1 - 6.0), (x, p.1 + 6.0));
        let (start, anchor) = if left { (x - 2.0, Anchor::Right) } else { (x + 2.0, Anchor::Left) };
        pen.text((start, p.1 + HEIGHT * 0.5), name, HEIGHT, anchor);
        return true;
    }
    let up = p.1 >= c.1;
    let y = if up { p.1 - 8.0 } else { p.1 + 8.0 };
    pen.line(p, (p.0, y));
    pen.line((p.0 - 6.0, y), (p.0 + 6.0, y));
    pen.text((p.0 + 8.0, y + if up { 2.0 } else { HEIGHT }), name, HEIGHT, Anchor::Left);
    true
}

/// Both connection points of a part with polarity, plus or anode first.
fn poles_of(el: &[Connector]) -> Option<(usize, usize)> {
    let find = |names: [&str; 2]| el.iter().position(|p| names.contains(&p.designation()));
    let plus = find(["p", "A"]).unwrap_or(0);
    let minus = find(["n", "K"]).filter(|m| *m != plus).or((0..el.len()).find(|i| *i != plus))?;
    Some((plus, minus))
}

fn two_pole(pen: &mut Pen, el: &[Connector], name: &str) -> bool {
    let Some((plus, minus)) = poles_of(el) else { return false };
    let (a, b) = (el[plus].at, el[minus].at);
    let x = Axis::new(a, b);
    let is = |n: &str| name.starts_with(n);
    let l = if is("Capacitor") || is("ConstantVoltage") {
        1.5
    } else if is("Diode") || is("LED") {
        4f64.min(x.half - 1.0)
    } else {
        9f64.min(x.half - 2.0).max(3.0)
    };
    pen.line(a, x.on(-l));
    pen.line(x.on(l), b);
    let sign = |pen: &mut Pen, v: f64| {
        let p = x.at(-5.0, v);
        pen.centered(p.0, p.1 + 2.0, "+", 5.0);
    };
    if is("Capacitor") {
        for u in [-l, l] {
            pen.line(x.at(u, -6.0), x.at(u, 6.0));
        }
        if name == "CapacitorPol" {
            sign(pen, -7.0);
        }
    } else if is("ConstantVoltage") {
        pen.line(x.at(-l, -7.0), x.at(-l, 7.0));
        pen.line(x.at(l, -3.5), x.at(l, 3.5));
        sign(pen, -8.0);
    } else if is("Diode") || is("LED") {
        pen.path([x.at(-l, -4.5), x.at(-l, 4.5), x.on(l), x.at(-l, -4.5)]);
        pen.line(x.at(l, -4.5), x.at(l, 4.5));
        if is("LED") {
            for u in [-1.5, 1.5] {
                pen.arrow(x.at(u, -6.0), x.at(u + 4.0, -11.0));
            }
        }
    } else {
        pen.path([x.at(-l, -3.5), x.at(l, -3.5), x.at(l, 3.5), x.at(-l, 3.5), x.at(-l, -3.5)]);
        if is("Fuse") {
            pen.line(x.on(-l), x.on(l));
        }
        if let Some(wiper) = (0..el.len()).find(|i| is("Potentiometer") && *i != plus && *i != minus).map(|i| el[i].at) {
            let (p, q) = (x.at(0.0, -3.5), x.at(0.0, 3.5));
            pen.arrow(wiper, if gap(p, wiper) <= gap(q, wiper) { p } else { q });
        }
    }
    true
}

/// Zener diode, thyristor and photodiode.
fn diode(pen: &mut Pen, el: &[Connector], name: &str) -> bool {
    let Some((plus, minus)) = poles_of(el) else { return false };
    two_pole(pen, el, "Diode");
    let x = Axis::new(el[plus].at, el[minus].at);
    let l = 4f64.min(x.half - 1.0);
    if name.starts_with("ZDiode") {
        pen.line(x.at(l, -4.5), x.at(l - 2.0, -4.5));
        pen.line(x.at(l, 4.5), x.at(l + 2.0, 4.5));
    } else if name.starts_with("Thyristor") {
        if let Some(gate) = (0..el.len()).find(|i| *i != plus && *i != minus) {
            pen.line(el[gate].at, x.at(l, 4.5));
        }
    } else {
        for u in [-1.5, 1.5] {
            pen.arrow(x.at(u + 4.0, -11.0), x.at(u, -6.0));
        }
    }
    true
}

fn wave(pen: &mut Pen, s: &Subject, el: &[Connector]) -> bool {
    let (c, r) = (middle(s.extent), (half(s.extent) * 0.55).max(6.0));
    pen.circle(c, r);
    pen.path((0..13).map(|i| f64::from(i) / 12.0).map(|t| (c.0 - r * 0.6 + r * 1.2 * t, c.1 - r * 0.35 * (t * 2.0 * PI).sin())).collect::<Vec<_>>());
    for p in el.iter().map(|p| p.at) {
        let d = gap(p, c);
        if d > r {
            pen.line(p, (c.0 + (p.0 - c.0) / d * r, c.1 + (p.1 - c.1) / d * r));
        }
    }
    !el.is_empty()
}

fn transistor(pen: &mut Pen, el: &[Connector], pnp: bool) -> bool {
    let pin = |name: &str| el.iter().find(|p| p.designation() == name).map(|p| p.at);
    let (Some(b), Some(c), Some(e)) = (pin("B"), pin("C"), pin("E")) else { return false };
    let bar = b.0 + (c.0 - b.0) * 0.55;
    // The collector may lie below the emitter.
    let (y, h) = ((c.1 + e.1) / 2.0, (e.1 - c.1).abs() * 0.22);
    let d = if c.1 <= e.1 { h } else { -h };
    pen.line(b, (bar, b.1));
    pen.line((bar, y - h), (bar, y + h));
    pen.line((bar, y - d * 0.5), (c.0, y - d * 1.6));
    pen.line((c.0, y - d * 1.6), c);
    let (inner, outer) = ((bar, y + d * 0.5), (c.0, y + d * 1.6));
    if pnp {
        pen.arrow(outer, inner);
    } else {
        pen.arrow(inner, outer);
    }
    pen.line(outer, e);
    pen.circle(((bar + c.0) / 2.0, y), (c.0 - bar).abs().max(h * 1.8) * 0.95);
    true
}

/// A machine or a meter. FluidSIM draws some connection points inside of its circle: this one lies between them.
fn circle(pen: &mut Pen, s: &Subject, lines: &[&str], part: f64) {
    let el: Vec<Point> = s.electric().iter().map(|p| p.at).collect();
    let (a, b) = s.extent;
    let mut c = middle(s.extent);
    let mut r = (half(s.extent) * part).max(7.0);
    let free = |c: Point| el.iter().map(|&p| gap(p, c)).fold(f64::MAX, f64::min) - 4.0;
    if !el.is_empty() && free(c) < r - 1.0 {
        let mut best = (0.0, c);
        for i in 0..25 {
            for j in 0..25 {
                let p = (a.0 + (b.0 - a.0) * f64::from(i) / 24.0, a.1 + (b.1 - a.1) * f64::from(j) / 24.0);
                let room = [free(p), p.0 - a.0, b.0 - p.0, p.1 - a.1, b.1 - p.1].into_iter().fold(r, f64::min);
                if room > best.0 {
                    best = (room, p);
                }
            }
        }
        // Better between the rows of connection points, where each line goes straight to the circle.
        let mut rows: Vec<(f64, Vec<Point>)> = Vec::new();
        for &p in &el {
            let y = p.1.round_ties_even();
            match rows.iter_mut().find(|row| row.0 == y) {
                Some(row) => row.1.push(p),
                None => rows.push((y, vec![p])),
            }
        }
        let off = |row: &(f64, Vec<Point>)| (row.0 - c.1).abs();
        let main = rows.iter().rev().max_by(|p, q| p.1.len().cmp(&q.1.len()).then(off(q).total_cmp(&off(p))));
        if let Some(main) = main.filter(|m| m.1.len() >= 2) {
            let across = rows.iter().rev().filter(|o| o.1.len() >= 2 && (o.0 - c.1) * (main.0 - c.1) < 0.0).max_by(|p, q| (p.0 - main.0).abs().total_cmp(&(q.0 - main.0).abs()));
            let mut xs: Vec<f64> = main.1.iter().map(|p| p.0).collect();
            xs.sort_by(f64::total_cmp);
            let p = (xs[xs.len() / 2], across.map_or(c.1, |o| (main.0 + o.1[0].1) / 2.0));
            let room = free(p).min(r);
            if room >= 0.8 * best.0 && main.1.iter().chain(across.iter().flat_map(|o| &o.1)).all(|q| (q.0 - p.0).abs() < room) {
                best = (room, p);
            }
        }
        if best.0 >= 7.0 {
            (r, c) = best;
        }
    }
    pen.circle(c, r);
    let height = (r * 0.55).min(9.0);
    for (i, line) in lines.iter().enumerate() {
        pen.centered(c.0, c.1 + height * 0.4 + (i as f64 - (lines.len() - 1) as f64 / 2.0) * height * 1.15, line, height);
    }
    el.iter().for_each(|&p| pen.lead(p, c, r));
}

/// A switch of several poles: a make contact for each, coupled; breakers with a cross at the fixed contact.
fn poles(pen: &mut Pen, el: &[Connector], reference: &str) -> bool {
    let pin = |n: usize| el.iter().find(|p| (if p.designation().is_empty() { p.id() } else { p.designation() }) == n.to_string()).map(|p| p.at);
    let mut middles = Vec::new();
    for (a, b) in (1..12).step_by(2).filter_map(|n| pin(n).zip(pin(n + 1))) {
        let x = Axis::new(a, b);
        let l = 7f64.min(x.half - 2.0);
        pen.line(a, x.on(-l));
        pen.line(x.on(l), b);
        pen.line(x.on(l), x.at(-l - 1.0, -6.0));
        for d in [2.5, -2.5] {
            pen.line(x.at(-l - 2.5, -d), x.at(-l + 2.5, d));
        }
        middles.push(x.at(0.0, -3.5));
    }
    let Some((&first, &last)) = middles.first().zip(middles.last()) else { return false };
    if middles.len() > 1 {
        pen.dashed(first, last);
    }
    if reference.contains("MotorCircuitBreaker") || reference.contains("MotorProtection") {
        pen.dashed(first, (first.0 - 14.0, first.1));
        pen.rect((first.0 - 24.0, first.1 - 5.0), (first.0 - 14.0, first.1 + 5.0));
        pen.centered(first.0 - 19.0, first.1 + 2.5, "I>", 5.0);
    }
    true
}

fn converter(pen: &mut Pen, s: &Subject, el: &[Connector]) {
    let (mut a, mut b) = s.extent;
    if let Some((p, q)) = crate::file::bounds(&el.iter().map(|p| p.at).collect::<Vec<_>>()) {
        (a.0, b.0) = (p.0 + 8.0, q.0 - 8.0);
    }
    if b.0 - a.0 < 16.0 {
        let x = (a.0 + b.0) / 2.0;
        (a.0, b.0) = (x - 10.0, x + 10.0);
    }
    pen.rect(a, b);
    pen.line((a.0, b.1), (b.0, a.1));
    let height = ((b.1 - a.1) * 0.4).clamp(5.0, 8.0);
    pen.text((a.0 + 1.5, a.1 + height + 0.5), "~", height, Anchor::Left);
    pen.text((b.0 - 1.5, b.1 - 1.5), "=", height, Anchor::Right);
    pen.stubs(el, (a, b));
}

fn transformer(pen: &mut Pen, s: &Subject, el: &[Connector]) {
    let (c, r) = (middle(s.extent), (half(s.extent) * 0.5).max(6.0));
    let upright = s.extent.1 .1 - s.extent.0 .1 >= s.extent.1 .0 - s.extent.0 .0;
    let at = |d: f64| if upright { (c.0, c.1 + d) } else { (c.0 + d, c.1) };
    let (first, second) = (at(-r * 0.6), at(r * 0.6));
    pen.circle(first, r);
    pen.circle(second, r);
    for p in el.iter().map(|p| p.at) {
        let before = if upright { p.1 < c.1 } else { p.0 < c.0 };
        pen.lead(p, if before { first } else { second }, r);
    }
}

fn inductor(pen: &mut Pen, el: &[Connector]) -> bool {
    let [a, b, ..] = el else { return false };
    let x = Axis::new(a.at, b.at);
    let l = 10f64.min(x.half - 1.0);
    pen.line(a.at, x.on(-l));
    pen.line(x.on(l), b.at);
    let arc = |i: i32| (0..9).map(move |j| (f64::from(i), f64::from(j) * PI / 8.0));
    pen.path((0..4).flat_map(arc).map(|(i, t)| x.at(-l + i * l / 2.0 + l / 4.0 - t.cos() * l / 4.0, -t.sin() * l / 4.0)).collect::<Vec<_>>());
    true
}

fn amplifier(pen: &mut Pen, s: &Subject, el: &[Connector]) -> bool {
    let Some(out) = (0..el.len()).rev().max_by(|&i, &j| el[i].at.0.total_cmp(&el[j].at.0)).filter(|_| el.len() >= 3) else { return false };
    let c = middle(s.extent);
    let (left, right, h) = (c.0 - 12.0, c.0 + 12.0, 14.0);
    pen.path([(left, c.1 - h), (left, c.1 + h), (right, c.1), (left, c.1 - h)]);
    pen.text((left + 2.0, c.1 - h / 2.0 + 2.0), "−", 6.0, Anchor::Left);
    pen.text((left + 2.0, c.1 + h / 2.0 + 2.0), "+", 6.0, Anchor::Left);
    for (i, p) in el.iter().map(|p| p.at).enumerate() {
        if i == out {
            if (p.1 - c.1).abs() < 1.0 {
                pen.line(p, (right, c.1));
            } else {
                pen.path([p, (right + 3.0, p.1), (right + 3.0, c.1), (right, c.1)]);
            }
        } else if p.0 < c.0 - 2.0 {
            let y = p.1.clamp(c.1 - h + 3.0, c.1 + h - 3.0);
            pen.path([p, (left - 3.0, p.1), (left - 3.0, y), (left, y)]);
        } else {
            pen.line(p, (p.0, c.1 + (h * 0.5).copysign(p.1 - c.1)));
        }
    }
    true
}

/// A block after IEC 60617-12: inputs at the left, outputs at the right, supply and clock from above and below.
pub(super) fn logic(pen: &mut Pen, s: &Subject) -> bool {
    let xs = || s.pins.iter().map(|p| p.at.0);
    let (first, last) = (xs().fold(f64::MAX, f64::min), xs().fold(f64::MIN, f64::max));
    if s.pins.is_empty() {
        return false;
    }
    let (sign, negated) = LOGIC.iter().find(|l| s.name.starts_with(l.0)).map_or(("", false), |l| (l.1, l.2));
    let ((x0, y0), (x1, y1)) = s.extent;
    let x = (x0 + x1) / 2.0;
    let input = |p: Point| p.0 <= first + 0.5 && p.0 < x;
    let output = |p: Point| p.0 >= last - 0.5 && p.0 > x;
    let mut a = if s.pins.iter().any(|p| input(p.at)) { first + 6.0 } else { x0 };
    let mut b = if s.pins.iter().any(|p| output(p.at)) { last - if negated { 10.0 } else { 6.0 } } else { x1 };
    if b - a < 14.0 {
        (a, b) = ((a + b) / 2.0 - 7.0, (a + b) / 2.0 + 7.0);
    }
    pen.rect((a, y0), (b, y1));
    if !sign.is_empty() {
        let height = f64::max(8f64.min((y1 - y0) * 0.45).min((b - a) / sign.chars().count() as f64 * 1.4), 4.0);
        pen.centered((a + b) / 2.0, (y0 + y1) / 2.0 + height / 2.0, sign, height);
    }
    for p in s.pins.iter().map(|p| p.at) {
        if input(p) {
            pen.line(p, (a, p.1));
        } else if output(p) && negated {
            pen.circle((b + 2.0, p.1), 2.0);
            pen.line(p, (b + 4.0, p.1));
        } else if output(p) {
            pen.line(p, (b, p.1));
        } else if p.1 <= y0 {
            pen.line(p, (p.0, y0));
        } else if p.1 >= y1 {
            pen.line(p, (p.0, y1));
        }
    }
    true
}
