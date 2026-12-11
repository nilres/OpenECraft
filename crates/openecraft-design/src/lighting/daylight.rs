//! Daylight in a room: the light of the sky that comes through its windows and roof
//! windows, as a share of the light under the open sky. With the overcast sky of the
//! CIE that share is the **daylight factor**: it needs no place, no north and no time.
//!
//! **The sky** ([`Sky`]) has a luminance for every direction; the overcast one is three
//! times as bright at the zenith as at the horizon. Below the horizon lies the ground,
//! which sends back [`GROUND`] of the light under the open sky. The luminances are
//! scaled so that a plane under the open sky gets 100: every value of a scene with a sky
//! is percent ([`outside`]).
//!
//! **A window** ([`Window`]) is an opening the sky is seen through. It is cut into
//! cells, finer the nearer a point is; a cell gives a point the share of the sky it
//! stands for – its configuration factor from there ([`super::indirect::factor`]),
//! exact at any distance – times the luminance of the sky behind its middle
//! ([`from_sky`]). The glass, the frame and the
//! dirt on the glass take their shares ([`Pane::passes`]): the light transmittance and
//! the frame share of the window, typed ([`set_glazing`]), else from its part
//! (`Light transmittance: 70 %`, `Frame share: 30 %`), else the usual values. The depth
//! of the wall around a window and what stands outside are not seen: the sky is free.
//! A window in a wall another room of the level lies behind sees no sky.
//!
//! **Reflected light** is that of the luminaires' calculation: the light of the sky
//! lands on the surfaces of the room ([`first_light`], scaled so that what lands is what
//! comes in through each window) and is passed on by [`super::indirect`].
//!
//! **What is asked for** ([`target`]): the daylight factor of the use of the room or a
//! typed one, reached where at least [`SHARE`] of the working plane has it ([`meets`]).

use super::grid::Grid;
use super::indirect::{dot, factor, len, sub, Patch};
use super::result::Calculation;
use super::scene::{Scene, Window};
use super::visibility::{sees, V3};
use super::{use_of, RoomLighting};
use crate::issue::{Issue, Severity};
use crate::model::lighting::Glazing;
use crate::model::Project;
use crate::panel::{self, roofs, EnclosureExt, Face, Opening};
use crate::parts::Part;
use openecraft_i18n::{tr, tr_fmt};
use std::f64::consts::PI;

/// Light transmittance of a glazing nothing is known of: double glazing.
pub const TRANSMITTANCE: f32 = 0.7;
/// Share of a window that is frame and bars when nothing is known of it.
pub const FRAME: f32 = 0.3;
/// Reflectance of the ground outside.
pub const GROUND: f64 = 0.2;
/// Reflectance of a pane seen from inside.
pub const PANE: f64 = 0.1;
/// The share of the working plane that has to reach the daylight factor asked for.
pub const SHARE: f64 = 0.5;
/// Largest side of a cell of a window, m: small enough for the shadow of a desk.
const COARSE: f64 = 0.5;
/// A cell is cut on while its side is more than this share of its distance, so that
/// the sky behind it is of one brightness; down to this side, m, and this often.
const NEAR: f64 = 0.35;
const FINE: f64 = 0.02;
const DEPTH: usize = 6;
/// How far a line of sight to a window ends in front of it, m.
const NUDGE: f64 = 1e-4;
/// How far behind the outside of a wall another room is looked for, mm.
const BEHIND: f32 = 200.0;
const MM: f64 = 0.001;

/// A sky: how bright it is in every direction, as a share of what it gives a plane
/// under it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Sky {
    /// The overcast sky of the CIE: three times as bright at the zenith as at the horizon.
    Overcast,
    /// The same luminance everywhere.
    Even,
}

impl Sky {
    /// The luminance towards a direction whose height over its length is `up` (the sine
    /// of its elevation), times π and so that a plane under the open sky gets 100: a
    /// surface that fills the share F of what a small area sees gives it F times this.
    /// Below the horizon it is the ground.
    pub fn radiance(self, up: f64) -> f64 {
        if up <= 0.0 {
            return GROUND * 100.0;
        }
        match self {
            Sky::Even => 100.0,
            Sky::Overcast => 100.0 * 9.0 / 7.0 * (1.0 + 2.0 * up) / 3.0,
        }
    }
}

/// What a plane outside that faces `normal` (length 1) gets from the sky and the ground,
/// in percent of a plane under the open sky: 100 facing up.
pub fn outside(sky: Sky, normal: V3) -> f64 {
    const BANDS: usize = 180;
    const TURNS: usize = 360;
    let (rise, turn) = (PI / BANDS as f64, 2.0 * PI / TURNS as f64);
    let mut sum = 0.0;
    for band in 0..BANDS {
        let elevation = -PI / 2.0 + (band as f64 + 0.5) * rise;
        let (up, flat) = (elevation.sin(), elevation.cos());
        let toward: f64 = (0..TURNS)
            .map(|k| {
                let around = (k as f64 + 0.5) * turn;
                (normal[0] * flat * around.cos() + normal[1] * flat * around.sin() + normal[2] * up).max(0.0)
            })
            .sum();
        sum += sky.radiance(up) / PI * toward * flat * rise * turn;
    }
    sum
}

/// What window `w` gives a small area at `p` that faces `n` (length 1), percent.
fn through(scene: &Scene, sky: Sky, w: &Window, p: V3, n: V3) -> f64 {
    // From behind the glass, or in its plane, nothing is seen of it.
    if !w.open || w.passes <= 0.0 || dot(w.normal, sub(p, w.corners[0])) <= 1e-6 {
        return 0.0;
    }
    let (u, v) = (sub(w.corners[1], w.corners[0]), sub(w.corners[3], w.corners[0]));
    let cells = |side: V3| ((len(side) / COARSE).ceil() as usize).max(1);
    let (nu, nv) = (cells(u), cells(v));
    let mut rows: Vec<f64> = (0..=nv).map(|j| j as f64 / nv as f64).collect();
    // The sky ends at the height of the point, the ground begins: no cell of a window
    // in a wall lies across that line.
    if u[2].abs() < 1e-9 && v[2].abs() > 1e-9 {
        let level = (p[2] - w.corners[0][2]) / v[2];
        if let Some(j) = rows.iter().position(|t| *t > level + 1e-6).filter(|&j| j > 0 && level > rows[j - 1] + 1e-6) {
            rows.insert(j, level);
        }
    }
    let at = |s: f64, t: f64| [0, 1, 2].map(|k| w.corners[0][k] + u[k] * s + v[k] * t);
    let mut sum = 0.0;
    for i in 0..nu {
        let (s0, s1) = (i as f64 / nu as f64, (i + 1) as f64 / nu as f64);
        for t in rows.windows(2) {
            sum += cell(scene, sky, w, p, n, [at(s0, t[0]), at(s1, t[0]), at(s1, t[1]), at(s0, t[1])], 0);
        }
    }
    sum * w.passes
}

/// What the piece `quad` of window `w` gives a small area at `p` facing `n`, before
/// the glass takes its share.
fn cell(scene: &Scene, sky: Sky, w: &Window, p: V3, n: V3, quad: [V3; 4], depth: usize) -> f64 {
    let middle = [0, 1, 2].map(|k| (quad[0][k] + quad[1][k] + quad[2][k] + quad[3][k]) / 4.0);
    let toward = sub(middle, p);
    let far = len(toward);
    let side = len(sub(quad[1], quad[0])).max(len(sub(quad[3], quad[0])));
    if depth < DEPTH && side > FINE && side > NEAR * far {
        let between = |a: V3, b: V3| [0, 1, 2].map(|k| (a[k] + b[k]) / 2.0);
        let [a, b, c, d] = quad;
        let (ab, bc, cd, da) = (between(a, b), between(b, c), between(c, d), between(d, a));
        return [[a, ab, middle, da], [ab, b, bc, middle], [middle, bc, c, cd], [da, middle, cd, d]].into_iter().map(|q| cell(scene, sky, w, p, n, q, depth + 1)).sum();
    }
    let share = factor(p, n, &quad);
    let inside = [0, 1, 2].map(|k| middle[k] + w.normal[k] * NUDGE);
    if share > 0.0 && far > 0.0 && sees(scene, p, inside) { share * sky.radiance(toward[2] / far) } else { 0.0 }
}

/// What the sky gives a small area at `p` that faces `n` (length 1) through the windows
/// of the scene, in percent of a plane under the open sky.
pub fn from_sky(scene: &Scene, sky: Sky, p: V3, n: V3) -> f64 {
    scene.windows.iter().map(|w| through(scene, sky, w, p, n)).sum()
}

/// The light of the sky at the points of the grid, on a plane seen from above, percent;
/// 0 at the points that are no part of the working plane.
pub fn direct(scene: &Scene, sky: Sky, grid: &Grid) -> Vec<f64> {
    let points: Vec<usize> = (0..grid.inside.len()).collect();
    crate::parallel::par_map(&points, |&i| {
        if !grid.inside[i] {
            return 0.0;
        }
        let q = grid.point(i);
        from_sky(scene, sky, [q[0], q[1], scene.plane], [0.0, 0.0, 1.0])
    })
}

/// The light of the sky on each patch, percent: window by window the mean of four
/// places of the patch, scaled so that the patches get what comes in through that
/// window. All of it lands: the room is closed.
pub fn first_light(scene: &Scene, sky: Sky, patches: &[Patch]) -> Vec<f64> {
    let all: Vec<usize> = (0..patches.len()).collect();
    let mut received = vec![0.0; patches.len()];
    for w in scene.windows.iter().filter(|w| w.open && w.passes > 0.0) {
        let mut of_one = crate::parallel::par_map(&all, |&j| {
            let p = &patches[j];
            let (along, up) = (sub(p.corners[1], p.corners[0]), sub(p.corners[3], p.corners[0]));
            [(-0.25, -0.25), (0.25, -0.25), (0.25, 0.25), (-0.25, 0.25)]
                .into_iter()
                .map(|(s, t)| {
                    let at = [0, 1, 2].map(|k| p.centre[k] + s * along[k] + t * up[k] + p.normal[k] * NUDGE);
                    through(scene, sky, w, at, p.normal) / 4.0
                })
                .sum::<f64>()
        });
        let area = len(super::indirect::cross(sub(w.corners[1], w.corners[0]), sub(w.corners[3], w.corners[0])));
        let entering = outside(sky, w.normal.map(|k| -k)) * area * w.passes;
        let landed: f64 = of_one.iter().zip(patches).map(|(e, p)| e * p.area).sum();
        if landed > 0.0 {
            of_one.iter_mut().for_each(|e| *e *= entering / landed);
        }
        received.iter_mut().zip(of_one).for_each(|(sum, e)| *sum += e);
    }
    received
}

/// A window of a room as the daylight calculation takes it.
#[derive(Clone, Debug, PartialEq)]
pub struct Pane {
    /// The item of a window in a wall, or the roof window.
    pub id: u64,
    /// The wall it is in, counted from 1; 0: a roof window.
    pub wall: usize,
    /// Its width and its height (a roof window: its length up the slope), mm.
    pub size: [f32; 2],
    /// Light transmittance of its glass and the share of its opening that is frame.
    pub transmittance: f32,
    pub frame: f32,
    /// The transmittance and the frame share are typed for this window.
    pub typed: [bool; 2],
    /// The sky is seen through it: no other room of the level lies behind its wall.
    pub open: bool,
    /// The corners of its opening (x and z of the floor plan and the height, m) and the
    /// direction into the room.
    pub corners: [V3; 4],
    pub normal: V3,
}

impl Pane {
    /// The share of the daylight on its opening that comes through, with `dirt` the
    /// share dirt on the glass leaves.
    pub fn passes(&self, dirt: f32) -> f64 {
        f64::from(self.transmittance * (1.0 - self.frame) * dirt)
    }
}

/// A share a part states: `0.7`, `0,7` or `70 %`.
fn share(text: &str) -> Option<f32> {
    let text = text.trim().replace(',', ".");
    let end = text.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(text.len());
    let value: f32 = text[..end].parse().ok()?;
    let value = if text[end..].trim_start().starts_with('%') { value / 100.0 } else { value };
    (0.0..=1.0).contains(&value).then_some(value)
}

/// The light transmittance and the frame share part `part` states in its technical
/// data (`Light transmittance: 70 %`, `Frame share: 30 %`).
pub fn stated(part: &Part) -> [Option<f32>; 2] {
    [part.tech_value("Light transmittance").and_then(share).filter(|v| *v > 0.0), part.tech_value("Frame share").and_then(share).filter(|v| *v < 1.0)]
}

/// The transmittance and the frame share of a window: typed, else of its part, else
/// the usual values; and which of them are typed.
fn glazing(prj: &Project, typed: [Option<f32>; 2], part: &str) -> (f32, f32, [bool; 2]) {
    let of_part = if part.is_empty() { [None; 2] } else { panel::part_by_number(prj, part).map_or([None; 2], stated) };
    (typed[0].or(of_part[0]).unwrap_or(TRANSMITTANCE), typed[1].or(of_part[1]).unwrap_or(FRAME), typed.map(|v| v.is_some()))
}

/// The windows of room `ri`: those in its walls in the order of its items, then the
/// roof windows over it. Windows in inner walls look into the room itself and are none.
pub fn panes(prj: &Project, ri: usize) -> Vec<Pane> {
    let Some(e) = prj.layout.enclosures.get(ri).filter(|e| e.is_room()) else { return Vec::new() };
    let poses = panel::site_poses(prj);
    let Some(pose) = poses.get(ri) else { return Vec::new() };
    let mut out = Vec::new();
    for it in e.items.iter().filter(|i| i.opening == Opening::Window) {
        let Face::Wall(n) = it.face else { continue };
        let Some(wall) = panel::side(e, it.face) else { continue };
        let (s, r, sill) = (wall.start(), wall.right(), e.height - it.y - it.h);
        let at = |along: f32, height: f32| [f64::from(s[0] + r[0] * along) * MM, f64::from(s[1] + r[1] * along) * MM, f64::from(height) * MM];
        // Another room of the level behind the wall: a window into it, not to the sky.
        let middle = it.x + it.w / 2.0;
        let behind = [s[0] + r[0] * middle - wall.normal[0] * (e.wall() + BEHIND), s[1] + r[1] * middle - wall.normal[1] * (e.wall() + BEHIND)];
        let plant = pose.apply([behind[0], 0.0, behind[1]]);
        let open = !prj.layout.enclosures.iter().enumerate().any(|(k, o)| {
            k != ri && o.is_room() && o.level == e.level && poses.get(k).is_some_and(|p| {
                let q = p.local(plant);
                super::grid::inside(&panel::outline(o).into_iter().map(|c| [f64::from(c[0]), f64::from(c[1])]).collect::<Vec<_>>(), [f64::from(q[0]), f64::from(q[2])])
            })
        });
        let typed = e.glazings.iter().find(|g| g.item == it.id).map_or([None; 2], |g| [g.transmittance, g.frame]);
        let (transmittance, frame, typed) = glazing(prj, typed, &it.part);
        out.push(Pane {
            id: it.id,
            wall: usize::from(n) + 1,
            size: [it.w, it.h],
            transmittance,
            frame,
            typed,
            open,
            corners: [at(it.x, sill), at(it.x + it.w, sill), at(it.x + it.w, sill + it.h), at(it.x, sill + it.h)],
            normal: [f64::from(wall.normal[0]), f64::from(wall.normal[1]), 0.0],
        });
    }
    let roofs_of = panel::buildings::building_of(&prj.layout, ri).map(|bi| &prj.layout.buildings[bi].roofs);
    for (roof, window, quad) in roofs::room_windows(prj, &poses, ri) {
        let Some(w) = roofs_of.and_then(|r| r.get(roof)).and_then(|r| r.windows.get(window)) else { continue };
        let corners = quad.map(|q| [f64::from(q[0]) * MM, f64::from(q[2]) * MM, f64::from(q[1]) * MM]);
        let across = super::indirect::cross(sub(corners[1], corners[0]), sub(corners[3], corners[0]));
        let size = len(across);
        if size <= 0.0 {
            continue;
        }
        // Into the room is down.
        let normal = across.map(|k| if across[2] > 0.0 { -k / size } else { k / size });
        let (transmittance, frame, typed) = glazing(prj, [w.transmittance, w.frame], &w.part);
        out.push(Pane { id: w.id, wall: 0, size: [w.width, w.length], transmittance, frame, typed, open: true, corners, normal });
    }
    out
}

/// The windows of room `ri` for a scene.
pub fn windows(prj: &Project, ri: usize) -> Vec<Window> {
    let dirt = prj.layout.enclosures.get(ri).map_or(1.0, |e| e.lighting.glass_dirt);
    panes(prj, ri).into_iter().map(|p| Window { id: p.id, corners: p.corners, normal: p.normal, passes: p.passes(dirt), open: p.open }).collect()
}

/// Types the light transmittance of the glass (above 0 to 1) and the share that is
/// frame (0 to less than 1) of window `id` – a window in a wall of a room or a roof
/// window; `None` keeps a value, `reset` takes both back to what its part or the usual
/// values say first.
pub fn set_glazing(prj: &mut Project, id: u64, transmittance: Option<f32>, frame: Option<f32>, reset: bool) -> Result<(), String> {
    if transmittance.is_some_and(|v| !(v > 0.0 && v <= 1.0)) {
        return Err(tr("The light transmittance of a glass is above 0 and at most 1").to_string());
    }
    if frame.is_some_and(|v| !(0.0..1.0).contains(&v)) {
        return Err(tr("The frame takes 0 to less than 1 of a window").to_string());
    }
    let change = |now: [Option<f32>; 2]| {
        let now = if reset { [None; 2] } else { now };
        [transmittance.or(now[0]), frame.or(now[1])]
    };
    if let Some(w) = prj.layout.buildings.iter_mut().flat_map(|b| b.roofs.iter_mut()).flat_map(|r| r.windows.iter_mut()).find(|w| w.id == id) {
        [w.transmittance, w.frame] = change([w.transmittance, w.frame]);
        return Ok(());
    }
    let is_window = |i: &panel::PanelItem| i.id == id && i.opening == Opening::Window;
    let e = prj.layout.enclosures.iter_mut().find(|e| e.is_room() && e.items.iter().any(is_window)).ok_or_else(|| tr_fmt!("No window {}", id))?;
    let [transmittance, frame] = change(e.glazings.iter().find(|g| g.item == id).map_or([None; 2], |g| [g.transmittance, g.frame]));
    // The glass of windows that are gone goes with it.
    let items: Vec<u64> = e.items.iter().map(|i| i.id).collect();
    e.glazings.retain(|g| g.item != id && items.contains(&g.item));
    if transmittance.is_some() || frame.is_some() {
        e.glazings.push(Glazing { item: id, transmittance, frame });
    }
    Ok(())
}

/// The daylight factor half of the working plane of a room has to reach, percent: its
/// typed one, else that of its use; 0: none is asked for.
pub fn target(l: &RoomLighting) -> f32 {
    if l.daylight > 0.0 { l.daylight } else { use_of(&l.usage).map_or(0.0, |u| u.daylight) }
}

/// The rooms a daylight factor is asked of.
pub fn rooms(prj: &Project) -> Vec<usize> {
    prj.layout.enclosures.iter().enumerate().filter(|(_, e)| e.is_room() && target(&e.lighting) > 0.0).map(|(ri, _)| ri).collect()
}

/// The daylight factors of room `ri` under the overcast sky; `None` if it is no room.
pub fn calculate(prj: &Project, ri: usize) -> Option<Calculation> {
    super::scene::daylight(prj, ri).map(|s| super::result::calculate(&s))
}

/// The share of the working plane of `c` that has at least `value`.
pub fn share_above(c: &Calculation, value: f64) -> f64 {
    let on = c.grid.points();
    if on.is_empty() { 0.0 } else { on.iter().filter(|&&i| f64::from(c.values[i]) >= value).count() as f64 / on.len() as f64 }
}

/// Whether the daylight of `c` reaches the daylight factor `target` (percent): at least
/// [`SHARE`] of the working plane has it.
pub fn meets(c: &Calculation, target: f32) -> bool {
    share_above(c, f64::from(target)) >= SHARE
}

/// Rooms that ask for a daylight factor of their own and do not have it: a room without
/// a window to the sky, and one whose working plane stays below it. What a use alone
/// asks for is a guide value: the report says whether it is reached, no warning does.
pub fn problems(prj: &Project) -> Vec<Issue> {
    let mut out = Vec::new();
    for ri in panel::rooms(&prj.layout) {
        let e = &prj.layout.enclosures[ri];
        let asked = e.lighting.daylight;
        if asked <= 0.0 {
            continue;
        }
        if !panes(prj, ri).iter().any(|p| p.open) {
            out.push(crate::issue!(Severity::Warning, None, "Room {} asks for a daylight factor of {} % and has no window to the sky", e.name, written(f64::from(asked))));
        } else if let Some(c) = calculate(prj, ri).filter(|c| !meets(c, asked)) {
            out.push(crate::issue!(Severity::Warning, None, "Room {} asks for a daylight factor of {} %: half of its working plane reaches {} %", e.name, written(f64::from(asked)), written(c.median)));
        }
    }
    out
}

/// A daylight factor as it is written, without its sign: a decimal below ten.
pub fn written(percent: f64) -> String {
    if percent >= 9.95 { format!("{percent:.0}") } else { format!("{percent:.1}") }
}

#[cfg(test)]
mod tests;
