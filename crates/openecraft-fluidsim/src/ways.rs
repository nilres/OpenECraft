//! What a directional valve joins in each of its positions, read from the lines in its boxes.

use crate::file::{number, points, Layer, Object, Point, Symbol};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) struct Position {
    /// From and to.
    pub ways: Vec<(String, String)>,
    pub blocked: Vec<String>,
}

/// From the supply to the consumer and the exhaust.
fn rank(port: &str) -> (u8, &str) {
    let rank = match port {
        "P" | "1" => 0,
        "X" | "Y" => 1,
        "A" | "B" | "2" | "4" | "C" | "D" => 2,
        "T" | "R" | "S" | "3" | "5" => 4,
        "L" => 5,
        _ => 3,
    };
    (rank, port)
}

/// The positions from left to right. `None`: no directional valve; `Err`: the lines cannot be read.
pub(crate) fn positions(symbol: &Symbol) -> Result<Option<Vec<Position>>, ()> {
    let Some((boxes, ports)) = symbol.valve() else { return Ok(None) };
    let mut names = BTreeMap::new();
    for c in ports.e.descendants("connector") {
        let at = (number(c, "cx").ok_or(())?, number(c, "cy").ok_or(())?);
        let name = c.attr("designation").filter(|d| !d.is_empty()).or(c.attr("ident")).unwrap_or("");
        names.insert((at.0.round_ties_even() as i64, at.1 < 0.0), name);
    }
    boxes.into_iter().map(|l| position(l, &names)).collect::<Result<_, _>>().map(Some)
}

/// The position without a signal and what says so: the side of the only spring, else the initial position.
pub(crate) fn rest(o: Object, count: usize) -> Option<usize> {
    let spring = |name: &str| o.value(name).eq_ignore_ascii_case("true");
    match (spring("springL"), spring("springR")) {
        (true, false) => Some(0),
        (false, true) => Some(count - 1),
        _ => o.value("posNoInit").parse::<usize>().ok().filter(|n| (1..=count).contains(n)).map(|n| n - 1),
    }
}

fn on(p: Point, (a, b): (Point, Point)) -> bool {
    let within = |p: f64, a: f64, b: f64| a.min(b) - 1e-6 <= p && p <= a.max(b) + 1e-6;
    within(p.0, a.0, b.0) && within(p.1, a.1, b.1) && ((b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0)).abs() < 1e-6
}

fn position(layer: &Layer, names: &BTreeMap<(i64, bool), &str>) -> Result<Position, ()> {
    let (mut lines, mut arrows, mut bars): (Vec<(Point, Point)>, Vec<Point>, Vec<Point>) = Default::default();
    for e in &layer.e.children {
        if e.name == "line" {
            let read = |name: &str, other: f64| if e.attr(name).is_none() { Ok(other) } else { number(e, name).ok_or(()) };
            let a = (read("x1", 0.0)?, read("y1", 0.0)?);
            let b = (read("x2", a.0)?, read("y2", a.1)?);
            if e.attr("end-cap") == Some("ortho1") {
                bars.push(a);
                continue;
            }
            lines.push((a, b));
            arrows.extend((e.attr("end-cap") == Some("arrow1")).then_some(b));
            arrows.extend((e.attr("start-cap") == Some("arrow1")).then_some(a));
        } else if e.name == "polyline" {
            lines.extend(points(e.attr("points").unwrap_or("")).ok_or(())?.windows(2).map(|w| (w[0], w[1])));
        }
    }
    let mut group: Vec<usize> = (0..lines.len()).collect();
    for i in 0..lines.len() {
        for j in 0..lines.len() {
            if i != j && group[i] != group[j] && (on(lines[i].0, lines[j]) || on(lines[i].1, lines[j])) {
                let (from, to) = (group[i], group[j]);
                group.iter_mut().filter(|g| **g == from).for_each(|g| *g = to);
            }
        }
    }
    // The connection points lie on the upper and the lower edge.
    let edge = lines.iter().flat_map(|l| [l.0 .1.abs(), l.1 .1.abs()]).fold(None, |m: Option<f64>, y| Some(m.map_or(y, |m| m.max(y)))).unwrap_or(12.0);
    let named = |p: Point| names.get(&(p.0.round_ties_even() as i64, p.1 < 0.0)).copied();
    let mut order = Vec::new();
    let mut ends: BTreeMap<usize, BTreeMap<(u8, &str), Point>> = BTreeMap::new();
    for (i, l) in lines.iter().enumerate() {
        for p in [l.0, l.1] {
            if let Some(name) = named(p).filter(|_| (p.1.abs() - edge).abs() <= 0.5) {
                if !order.contains(&group[i]) {
                    order.push(group[i]);
                }
                ends.entry(group[i]).or_default().insert(rank(name), p);
            }
        }
    }
    let mut ways: Vec<(&str, &str)> = Vec::new();
    for g in order.iter().map(|g| &ends[g]).filter(|g| g.len() > 1) {
        let (to, from): (Vec<_>, Vec<_>) = g.iter().partition(|(_, p)| arrows.contains(p));
        let all: Vec<(u8, &str)> = g.keys().copied().collect();
        let (first, last) = (all[0], all[all.len() - 1]);
        if !to.is_empty() && !from.is_empty() {
            ways.extend(from.iter().flat_map(|f| to.iter().map(move |t| (f.0 .1, t.0 .1))));
        } else if first.0 == 0 || last.0 < 4 {
            ways.extend(all[1..].iter().map(|n| (first.1, n.1)));
        } else {
            ways.extend(all[..all.len() - 1].iter().map(|n| (n.1, last.1)));
        }
    }
    let joined: BTreeSet<&str> = ways.iter().flat_map(|w| [w.0, w.1]).collect();
    let mut blocked: Vec<&str> = bars.iter().filter_map(|&p| named(p)).chain(names.values().copied()).filter(|n| !joined.contains(n)).collect();
    blocked.sort_by_key(|n| rank(n));
    blocked.dedup();
    Ok(Position { ways: ways.iter().map(|w| (w.0.to_string(), w.1.to_string())).collect(), blocked: blocked.iter().map(|b| b.to_string()).collect() })
}
