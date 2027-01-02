//! Pneumatic and hydraulic parts.

use super::{gap, half, middle, Axis, End, Extent, Pen, Subject};
use crate::file::{bounds, value, Connector, Point};
use crate::ways::Position;
use std::collections::HashMap;

pub(super) fn draw(pen: &mut Pen, s: &Subject, positions: &[Position]) -> bool {
    let r = s.o.reference();
    let any = |names: &[&str]| names.iter().any(|n| r.contains(n));
    if any(&["DirectionalValve", "Valve.Directional"]) {
        return valve(pen, s, positions);
    }
    if r.contains("Actuator") && r.to_uppercase().contains("CYL") {
        cylinder(pen, &s.pins.iter().copied().filter(|p| !p.is_electric()).collect::<Vec<_>>(), s.extent);
        return true;
    }
    if r == "Pneu.Supply.AirSupply" || r.ends_with("SimpleFlowSource") || r.ends_with("PumpBlock01") {
        source(pen, &s.pins, s.extent, r.starts_with("Hyd."));
        return true;
    }
    if r.ends_with("Supply.Tank") {
        let (a, b) = s.extent;
        pen.path([a, (a.0, b.1), b, (b.0, a.1)]);
        s.pins.iter().for_each(|p| pen.line(p.at, (p.at.0, b.1 - 3.0)));
        return true;
    }
    if any(&["Supply.Silencer", "Supply.BlindPlug"]) {
        let (a, b) = s.extent;
        pen.rect(a, b);
        if r.ends_with("BlindPlug") {
            pen.line(a, b);
            pen.line((a.0, b.1), (b.0, a.1));
        } else {
            (1..4).map(|i| a.1 + (b.1 - a.1) * f64::from(i) / 4.0).for_each(|y| pen.line((a.0, y), (b.0, y)));
        }
        pen.stubs(&s.pins, s.extent);
        return true;
    }
    if any(&[".Sensor.Manometer", ".Sensor.Flowmeter"]) || r.ends_with("Voltmeter") || r.ends_with("AmpereMeter") {
        let (c, r) = (middle(s.extent), (half(s.extent) - 1.0).max(5.0));
        pen.circle(c, r);
        pen.arrow((c.0 - r * 0.6, c.1 + r * 0.6), (c.0 + r * 0.6, c.1 - r * 0.6));
        s.pins.iter().for_each(|p| pen.lead(p.at, c, r));
        return true;
    }
    if r.starts_with("ET.") {
        return false;
    }
    if any(&["CheckValve", "ThrottleValve", "FlowControlValve2Way", "FlowValve.ShutoffValve", "Supply.Filter"]) {
        return between(pen, s, r);
    }
    if any(&["PressureReliefValve", "PressureReducingValve", "PressureRegulator"]) {
        return pressure_valve(pen, &s.pins, !r.contains("Relief"));
    }
    if any(&["ShuttleValve", "TwoPressureValve"]) {
        return logic_valve(pen, &s.pins, r.contains("TwoPressure"));
    }
    r.contains("Distributor") && distributor(pen, &s.pins)
}

/// Boxes with arrows and stops, operated from both sides.
fn valve(pen: &mut Pen, s: &Subject, positions: &[Position]) -> bool {
    let Some((boxes, ports)) = s.symbol.valve() else { return false };
    let named: HashMap<&str, (f64, bool)> = ports.e.descendants("connector").into_iter().map(|c| {
        let name = c.attr("designation").filter(|d| !d.is_empty()).or(c.attr("ident")).unwrap_or("");
        (name, (value(c, "cx") + ports.at.0, value(c, "cy") < 0.0))
    }).collect();
    let size = |name: &str, default: f64| boxes.iter().find_map(|l| l.e.child("rect")).and_then(|r| crate::file::number(r, name)).unwrap_or(default);
    let (width, half) = (size("width", 36.0), size("height", 24.0) / 2.0);
    let y = boxes[0].at.1;
    let edge = |upper: bool| if upper { y - half } else { y + half };
    let (left, right) = (boxes[0].at.0, boxes[boxes.len() - 1].at.0 + width);
    // The connection points are drawn at the position without a signal.
    let initial = s.o.value("posNoInit").parse::<f64>().map_or(1, |n| n as usize).clamp(1, boxes.len());
    let base = boxes[initial - 1].at.0;
    for (i, l) in boxes.iter().enumerate() {
        let (x, dx) = (l.at.0, l.at.0 - base);
        pen.rect((x, y - half), (x + width, y + half));
        let Some(position) = positions.get(i) else { continue };
        for (from, to) in &position.ways {
            let (Some(&(xa, a)), Some(&(xb, b))) = (named.get(from.as_str()), named.get(to.as_str())) else { continue };
            if a == b {
                pen.path([(dx + xa, edge(a)), (dx + xa, y), (dx + xb, y)]);
                pen.arrow((dx + xb, y), (dx + xb, edge(b)));
            } else {
                pen.arrow((dx + xa, edge(a)), (dx + xb, edge(b)));
            }
        }
        for &(x, upper) in position.blocked.iter().filter_map(|n| named.get(n.as_str())) {
            pen.ending((dx + x, edge(upper)), (dx + x, edge(upper) + if upper { 5.0 } else { -5.0 }), End::Bar);
        }
    }
    for c in ports.e.descendants("connector") {
        let p = (ports.at.0 + value(c, "cx"), ports.at.1 + value(c, "cy"));
        pen.line(p, (p.0, edge(p.1 < y)));
    }
    // Pilot lines lead to the operator of their side.
    for c in s.pins.iter().filter(|c| !s.symbol.layers[c.layer].is_position() && !std::ptr::eq(s.symbol.layers[c.layer].e, ports.e)) {
        let to = if c.at.0 < (left + right) / 2.0 { left - 6.0 } else { right + 6.0 };
        if (c.at.1 - y).abs() > 0.5 {
            pen.path([c.at, (c.at.0, y), (to, y)]);
        } else {
            pen.path([c.at, (to, y)]);
        }
    }
    for (side, start, d) in [('L', left, -1.0), ('R', right, 1.0)] {
        let mut x = start;
        for l in s.symbol.layers.iter().filter(|l| l.shown) {
            let Some(kind) = ["AEM", "AMAN", "AMECH", "APNEU", "PLT"].into_iter().find(|k| l.name.strip_prefix(k).is_some_and(|r| r.starts_with(side))) else { continue };
            x += d * match kind {
                "AEM" => {
                    let (a, b) = (x.min(x + 8.0 * d), x.max(x + 8.0 * d));
                    pen.rect((a, y - 6.0), (b, y + 6.0));
                    pen.line((a, y + 6.0), (b, y - 6.0));
                    8.0
                }
                "AMAN" => {
                    pen.line((x, y), (x + 8.0 * d, y));
                    pen.line((x + 8.0 * d, y - 5.0), (x + 8.0 * d, y + 5.0));
                    8.0
                }
                "AMECH" => {
                    pen.line((x, y), (x + 5.0 * d, y));
                    pen.circle((x + 8.0 * d, y), 3.0);
                    11.0
                }
                _ => {
                    pen.area([(x, y), (x + 6.0 * d, y - 4.0), (x + 6.0 * d, y + 4.0), (x, y)], true);
                    6.0
                }
            };
        }
        if s.o.value(if side == 'L' { "springL" } else { "springR" }).eq_ignore_ascii_case("true") {
            pen.spring(x, y, x + 12.0 * d, 4.0);
        }
    }
    true
}

/// With a spring if it has one connection point only.
fn cylinder(pen: &mut Pen, pins: &[Connector], (a, b): Extent) {
    let y = (a.1 + b.1) / 2.0;
    let end = a.0 + (b.0 - a.0) * 0.72;
    let half = (b.1 - a.1).min(24.0) / 2.0;
    pen.rect((a.0, y - half), (end, y + half));
    let piston = a.0 + (end - a.0) * 0.25;
    pen.line((piston, y - half), (piston, y + half));
    pen.rect((piston, y - 1.5), (b.0, y + 1.5));
    if pins.len() == 1 {
        pen.spring(piston + 2.0, y - half / 2.0, end - 2.0, 3.0);
    }
    pins.iter().for_each(|p| pen.line(p.at, (p.at.0, if p.at.1 > y { y + half } else { y - half })));
}

fn source(pen: &mut Pen, pins: &[Connector], extent: Extent, hydraulic: bool) {
    let (c, r) = (middle(extent), (half(extent) - 2.0).max(5.0));
    pen.circle(c, r);
    let top = c.1 - r;
    pen.area([(c.0, top + 1.0), (c.0 - 3.0, top + 6.0), (c.0 + 3.0, top + 6.0), (c.0, top + 1.0)], hydraulic);
    for p in pins.iter().map(|p| p.at) {
        let to = if p.1 < c.1 - r {
            (p.0, c.1 - r)
        } else if p.1 > c.1 + r {
            (p.0, c.1 + r)
        } else {
            (c.0 + r.copysign(p.0 - c.0), p.1)
        };
        pen.line(p, to);
    }
}

/// Parts in a line: check, throttle and shut-off valves, filters.
fn between(pen: &mut Pen, s: &Subject, reference: &str) -> bool {
    let piloted = reference.contains("PilotToOpen");
    if s.pins.len() != 2 && !(piloted && s.pins.len() == 3) {
        return false;
    }
    let pin = |id: &str| s.pins.iter().find(|p| p.id() == id).map(|p| p.at);
    // The free way of a check valve.
    let free = if piloted { pin("1").zip(pin("3")) } else { pin("2").zip(pin("1")) };
    let (a, b) = free.unwrap_or((s.pins[0].at, s.pins[1].at));
    let x = Axis::new(a, b);
    let r = 14f64.min(x.half - 1.0);
    let check = |pen: &mut Pen, v: f64| {
        pen.circle(x.at(2.0, v), 3.0);
        pen.path([x.at(-2.0, v - 4.0), x.at(-5.0, v), x.at(-2.0, v + 4.0)]);
    };
    let throttle = |pen: &mut Pen| {
        for d in [-1.0, 1.0] {
            pen.path([x.at(-5.0, 3.0 * d), x.at(0.0, d), x.at(5.0, 3.0 * d)]);
        }
        pen.arrow(x.at(-6.0, -6.0), x.at(6.0, 6.0));
    };
    let sides = |pen: &mut Pen, inner: f64| {
        pen.line(x.on(-r), x.on(-inner));
        pen.line(x.on(inner), x.on(r));
    };
    pen.line(a, x.on(-r));
    pen.line(b, x.on(r));
    if reference.contains("ThrottleCheck") {
        sides(pen, 6.0);
        throttle(pen);
        pen.path([x.on(-r + 2.0), x.at(-r + 2.0, 9.0), x.at(-6.0, 9.0)]);
        pen.path([x.at(6.0, 9.0), x.at(r - 2.0, 9.0), x.on(r - 2.0)]);
        check(pen, 9.0);
    } else if reference.contains("CheckValve") {
        sides(pen, 5.0);
        check(pen, 0.0);
        if let Some(pilot) = pin("2").filter(|_| piloted) {
            pen.dashed(pilot, x.at(0.0, 8.0));
        }
    } else if reference.contains("ShutoffValve") {
        pen.path([x.on(-r), x.at(-r, -4.0), x.at(r, 4.0), x.on(r), x.at(r, -4.0), x.at(-r, 4.0), x.on(-r)]);
    } else if reference.contains("Filter") {
        pen.path([x.on(-r), x.at(0.0, -r * 0.8), x.on(r), x.at(0.0, r * 0.8), x.on(-r)]);
        pen.dashed(x.at(0.0, -r * 0.8), x.at(0.0, r * 0.8));
    } else {
        sides(pen, 5.0);
        throttle(pen);
    }
    true
}

/// A relief valve is closed without pressure, a reducing one open.
fn pressure_valve(pen: &mut Pen, pins: &[Connector], open: bool) -> bool {
    let Some(extent) = bounds(&pins.iter().map(|p| p.at).collect::<Vec<_>>()).filter(|_| pins.len() >= 2) else { return false };
    let c = middle(extent);
    pen.rect((c.0 - 9.0, c.1 - 9.0), (c.0 + 9.0, c.1 + 9.0));
    if open {
        pen.arrow((c.0 - 3.0, c.1 + 9.0), (c.0 - 3.0, c.1 - 9.0));
    } else {
        pen.arrow((c.0 - 3.0, c.1 + 7.0), (c.0 + 3.0, c.1 - 7.0));
    }
    pen.spring(c.0 + 9.0, c.1, c.0 + 19.0, 3.0);
    pen.dashed((c.0 - 9.0, c.1 + 6.0), (c.0 - 15.0, c.1 + 6.0));
    for p in pins.iter().map(|p| p.at) {
        let vertical = (p.1 - c.1).abs() >= (p.0 - c.0).abs();
        pen.line(p, if vertical { (p.0, if p.1 < c.1 { c.1 - 9.0 } else { c.1 + 9.0 }) } else { (if p.0 < c.0 { c.0 - 9.0 } else { c.0 + 9.0 }, p.1) });
    }
    true
}

/// A shuttle valve or a two-pressure valve: a box between the inputs.
fn logic_valve(pen: &mut Pen, pins: &[Connector], both: bool) -> bool {
    if pins.len() != 3 {
        return false;
    }
    let out = pins.iter().position(|p| p.designation() == "2").unwrap_or(2);
    let inputs: Vec<Point> = pins.iter().enumerate().filter(|p| p.0 != out).map(|p| p.1.at).collect();
    let out = pins[out].at;
    let (a, b) = (inputs[0].0.min(inputs[1].0), inputs[0].0.max(inputs[1].0));
    let y = (inputs[0].1 + inputs[1].1) / 2.0;
    pen.rect((a + 6.0, y - 6.0), (b - 6.0, y + 6.0));
    pen.dot(((a + b) / 2.0, y), 3.0, both);
    pen.line((a, y), (a + 6.0, y));
    pen.line((b - 6.0, y), (b, y));
    for p in inputs.into_iter().filter(|p| (p.1 - y).abs() > 0.5) {
        pen.line(p, (p.0, y));
    }
    pen.path([out, (out.0, if out.1 < y { y - 6.0 } else { y + 6.0 })]);
    true
}

fn distributor(pen: &mut Pen, pins: &[Connector]) -> bool {
    if pins.is_empty() {
        return false;
    }
    let n = pins.len() as f64;
    let c = (pins.iter().map(|p| p.at.0).sum::<f64>() / n, pins.iter().map(|p| p.at.1).sum::<f64>() / n);
    for p in pins.iter().map(|p| p.at).filter(|&p| gap(p, c) > 0.0) {
        if (p.0 - c.0).abs() > 1.0 {
            pen.line(p, (p.0, c.1));
            pen.line((p.0, c.1), c);
        } else {
            pen.line(p, c);
        }
    }
    pen.dot(c, 1.5, true);
    true
}
