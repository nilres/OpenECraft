//! Moving the camera of the 3D view: orbit, pan, zoom at the pointer (walking on into
//! a room once close to the orbit centre), moving with the keyboard and the camera
//! gliding to a new view.

use openecraft_core::parts::vec3::{add, length, norm, scale, sub, Orbit, V3};
use crate::shortcuts::{Action, Shortcuts};
use egui::{InputState, Vec2};
use openecraft_ui::nav::Mod;
use std::f32::consts::{PI, TAU};

/// Nearest the camera comes to its orbit centre (mm); zooming in further walks on.
pub(super) const MIN_DIST: f32 = 150.0;
pub(super) const MAX_DIST: f32 = 200_000.0;
/// Steepest view from above or below, short of straight down.
pub(super) const MAX_PITCH: f32 = 1.5;
/// Distance walked on per unit of zoom (natural logarithm of the factor) at [`MIN_DIST`].
const WALK: f32 = 2000.0;
/// Nearest the camera comes to a solid face zoomed at (depth, mm): well beyond the
/// nearest depth drawn.
pub(super) const GAP: f32 = 3.0 * super::gpu3d::NEAR;

/// Turns the camera around its orbit centre by a drag of `dl` points.
pub(super) fn orbit(cam: &mut Orbit, dl: Vec2) {
    cam.yaw -= dl.x * 0.008;
    cam.pitch = (cam.pitch + dl.y * 0.008).clamp(-MAX_PITCH, MAX_PITCH);
}

/// Moves the camera with a drag of `dl` points; what lies at the depth of the orbit
/// centre follows the pointer. `f`: focal length in points.
pub(super) fn pan(cam: &mut Orbit, dl: Vec2, f: f32) {
    let (_, right, up, _) = cam.basis();
    let s = cam.dist / f;
    cam.target = add(cam.target, add(scale(right, -dl.x * s), scale(up, dl.y * s)));
}

/// Zooms by `factor` (above 1: closer) at the point `at` points from the centre of the
/// view: what lies there at the depth of the orbit centre stays under the pointer.
/// Closer than [`MIN_DIST`] the camera walks on along the ray through the pointer.
/// `surface`: depth of the solid face under the pointer; zooming in then closes in on it
/// by the factor, ever closer but never nearer than [`GAP`], and orbits no farther away.
pub(super) fn zoom_at(cam: &mut Orbit, factor: f32, at: Vec2, f: f32, surface: Option<f32>) {
    if !factor.is_finite() || factor <= 0.0 || factor == 1.0 {
        return;
    }
    let (eye, right, up, fwd) = cam.basis();
    if let Some(z) = surface.filter(|_| factor > 1.0) {
        if z <= GAP {
            return;
        }
        // The point `GAP` short of the surface on the ray through the pointer: the eye
        // moves towards it by the factor.
        let k = (z - GAP) / f;
        let before = add(add(eye, scale(fwd, z - GAP)), add(scale(right, at.x * k), scale(up, -at.y * k)));
        let new_eye = add(before, scale(sub(eye, before), 1.0 / factor));
        let seen = GAP + (z - GAP) / factor;
        cam.dist = (cam.dist / factor).clamp(GAP, seen.min(MAX_DIST));
        cam.target = add(new_eye, scale(fwd, cam.dist));
        return;
    }
    let s = cam.dist / f;
    let under = add(cam.target, add(scale(right, at.x * s), scale(up, -at.y * s)));
    let want = cam.dist / factor;
    // Closer than the nearest distance after closing in on a surface: no step back.
    let dist = want.clamp(MIN_DIST.min(cam.dist), MAX_DIST);
    cam.target = add(under, scale(sub(cam.target, under), dist / cam.dist));
    cam.dist = dist;
    if want < dist {
        cam.target = add(cam.target, scale(norm(sub(under, eye)), WALK * factor.ln()));
    }
}

/// Depth of the solid face a camera sees at a point of the view (points from its centre).
pub(super) type Surface<'a> = dyn Fn(&Orbit, Vec2) -> Option<f32> + 'a;

/// Pans and zooms by the wheel, a trackpad or the fingers (`centre`: middle of the
/// view); gives whether the camera moved.
pub(super) fn gesture(cam: &mut Orbit, g: &openecraft_ui::nav::Gesture, centre: egui::Pos2, f: f32, surface: &Surface) -> bool {
    if g.pans() {
        pan(cam, g.pan, f);
    }
    if g.zooms() {
        let at = g.at.map_or(Vec2::ZERO, |q| q - centre);
        zoom_at(cam, g.zoom, at, f, surface(cam, at));
    }
    g.pans() || g.zooms()
}

/// Moves the camera with its orbit centre: `ahead` level in the direction looked at,
/// `side` to the right, `rise` up (mm).
pub(super) fn walk(cam: &mut Orbit, ahead: f32, side: f32, rise: f32) {
    let (s, c) = cam.yaw.sin_cos();
    cam.target = add(cam.target, [-s * ahead + c * side, rise, -c * ahead - s * side]);
}

/// Keys held for moving: ahead, to the right, up, closer (each -1, 0 or 1) and whether
/// the modifier `fast` is held. The modifier `fast` is left out of the keys; others
/// must be the ones of a key (Ctrl+S, Ctrl+A are shortcuts).
pub(super) fn held(i: &InputState, sc: &Shortcuts, fast: Option<Mod>) -> ([f32; 4], bool) {
    let fast = fast.filter(|f| f.held(i.modifiers));
    let mut m = i.modifiers;
    match fast {
        Some(Mod::Shift) => m.shift = false,
        Some(Mod::Ctrl) => (m.ctrl, m.command, m.mac_cmd) = (false, false, false),
        Some(Mod::Alt) => m.alt = false,
        None => {}
    }
    let dir = Action::FLY.map(|(plus, minus)| sc.action_down(i, plus, m) as i8 as f32 - sc.action_down(i, minus, m) as i8 as f32);
    (dir, fast.is_some())
}

/// The directions of [`held`] without those an arrow key holds: the arrows move the control
/// point selected.
pub(super) fn without_arrows(i: &InputState, dir: [f32; 4]) -> [f32; 4] {
    let arrows = [egui::Key::ArrowLeft, egui::Key::ArrowRight, egui::Key::ArrowUp, egui::Key::ArrowDown];
    if arrows.iter().any(|k| i.key_down(*k)) { [0.0; 4] } else { dir }
}

/// Moves the camera for `dt` seconds with the keys held (see [`held`]); closer zooms at
/// the centre of the view.
pub(super) fn keys(cam: &mut Orbit, [ahead, side, rise, closer]: [f32; 4], fast: bool, dt: f32, surface: &Surface) {
    let speed = cam.dist.clamp(1000.0, 20000.0) * if fast { 2.4 } else { 0.8 } * dt;
    walk(cam, ahead * speed, side * speed, rise * speed);
    if closer != 0.0 {
        let factor = (closer * dt * if fast { 3.0 } else { 1.2 }).exp();
        zoom_at(cam, factor, Vec2::ZERO, 1.0, surface(cam, Vec2::ZERO));
    }
}

/// Moves `cam` a step of `dt` seconds towards `goal`; true once it is there.
pub(super) fn glide(cam: &mut Orbit, goal: &Orbit, dt: f32) -> bool {
    let t = 1.0 - (-dt * 10.0).exp();
    cam.yaw += turn(goal.yaw - cam.yaw) * t;
    cam.pitch += (goal.pitch - cam.pitch) * t;
    cam.dist *= (goal.dist / cam.dist).powf(t);
    cam.target = add(cam.target, scale(sub(goal.target, cam.target), t));
    let there = turn(goal.yaw - cam.yaw).abs() < 1e-3
        && (goal.pitch - cam.pitch).abs() < 1e-3
        && (goal.dist / cam.dist - 1.0).abs() < 1e-3
        && length(sub(goal.target, cam.target)) < goal.dist * 1e-3;
    if there {
        *cam = *goal;
    }
    there
}

/// An angle as the shortest turn, -π … π.
fn turn(a: f32) -> f32 {
    (a + PI).rem_euclid(TAU) - PI
}

/// The camera turned from where it is to look at `at`, closer to it.
pub(super) fn look_at(cam: &Orbit, at: V3) -> Orbit {
    let (eye, ..) = cam.basis();
    let d = sub(eye, at);
    let len = length(d).max(1.0);
    Orbit {
        yaw: d[0].atan2(d[2]),
        pitch: (d[1] / len).clamp(-1.0, 1.0).asin().clamp(-MAX_PITCH, MAX_PITCH),
        dist: (len * 0.6).clamp(MIN_DIST, MAX_DIST),
        target: at,
    }
}

/// Yaw and pitch of the starting view, from the front right and a little above.
pub(super) const ISO: (f32, f32) = (0.55, 0.3);

#[cfg(test)]
mod tests;
