//! The steps of the routing rules ([`crate::panel::route_rules`]) on the way of a cable through
//! the grid: the cells of a duct or path it avoids are closed to it, and it is led through a duct
//! or path over a point of its middle line, on a stretch of which it has to run.

use super::controls::route_through;
use super::grid::{Request, Space, Way};
use super::RoutingRules;
use crate::panel::network::Steps;
use crate::panel::route_rules::Places;
use crate::parts::vec3::{add, dist, scale, sub, V3};

/// The points of a duct or path that are tried, evenly along its middle line.
const TRIED: usize = 5;

/// The way of `req` from `a` to `b` that keeps all of `steps`, over the points `vias` as well
/// (the hinge of a swing frame); `None` where there is none.
pub(super) fn way(space: &mut Space, places: &Places, [a, b]: [V3; 2], vias: &[(usize, V3)], steps: &Steps, req: &Request, rules: &RoutingRules) -> Option<Way> {
    let req = Request { avoid: &steps.avoid, ..*req };
    if steps.through.is_empty() {
        return if vias.is_empty() { space.route_with(a, b, &req, rules, None).0 } else { route_through(space, a, b, vias, &req, rules).ok().map(|w| w.0) };
    }
    let lines: Vec<(u64, &[V3])> = steps.through.iter().map(|&id| places.line(id).map(|l| (id, l))).collect::<Option<_>>()?;
    for rank in 0..TRIED {
        let mut from = a;
        let mut points: Vec<(usize, V3)> = Vec::new();
        for &(id, line) in &lines {
            // The nearest to a straight way first; those it cannot use (closed, of another class) not.
            let mut on: Vec<V3> = tried(line).into_iter().filter(|q| space.holds(*q, id, &req)).collect();
            on.sort_by(|p, q| (dist(from, *p) + dist(*p, b)).total_cmp(&(dist(from, *q) + dist(*q, b))));
            from = *on.get(rank).or(on.last())?;
            points.push((usize::MAX, from));
        }
        let orders = [[vias, &points[..]].concat(), [&points[..], vias].concat()];
        for order in &orders[..if vias.is_empty() { 1 } else { 2 }] {
            let Ok((w, _)) = route_through(space, a, b, order, &req, rules) else { continue };
            if runs_through(space, &w, &lines, &req) {
                return Some(w);
            }
        }
    }
    None
}

/// `way` led straight in to the places where the sheath ends ([`super::sheath::straight_in`]);
/// as it is where it would not keep `steps` then.
pub(super) fn straight_in(space: &Space, places: &Places, way: Way, aims: [Option<V3>; 2], steps: &Steps, req: &Request) -> Way {
    if aims == [None; 2] {
        return way;
    }
    let req = Request { avoid: &steps.avoid, ..*req };
    let lines: Vec<(u64, &[V3])> = steps.through.iter().filter_map(|&id| Some((id, places.line(id)?))).collect();
    let led = super::sheath::straight_in(space, way.clone(), aims, &req);
    if space.keeps_out(&led.points, &req) && runs_through(space, &led, &lines, &req) { led } else { way }
}

/// The way runs along a stretch of each of the ducts and paths with these middle lines.
fn runs_through(space: &Space, way: &Way, lines: &[(u64, &[V3])], req: &Request) -> bool {
    lines.iter().all(|&(id, line)| space.runs_along(&way.points, id, line, req) >= (length(line) / 2.0).min(2.0 * space.cell))
}

fn length(line: &[V3]) -> f32 {
    line.windows(2).map(|s| dist(s[0], s[1])).sum()
}

/// Points spread along the line, none at its ends.
fn tried(line: &[V3]) -> Vec<V3> {
    let all = length(line);
    (0..TRIED)
        .filter_map(|k| {
            let mut left = all * (k as f32 + 0.5) / TRIED as f32;
            line.windows(2).find_map(|s| {
                let l = dist(s[0], s[1]);
                if left <= l && l > 0.0 {
                    return Some(add(s[0], scale(sub(s[1], s[0]), left / l)));
                }
                left -= l;
                None
            })
        })
        .collect()
}

#[cfg(test)]
mod tests;
