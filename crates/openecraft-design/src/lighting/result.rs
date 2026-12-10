//! The result of a lighting calculation of a room: the maintained illuminance at the
//! points of its working plane and the figures that sum it up.
//!
//! The light that reaches a point straight from the luminaires ([`super::direct`]) and
//! the light the surfaces of the room send on ([`super::indirect`]) are summed. The
//! reflected light is worked out in rounds ([`ROUNDS`]), and after each the result so
//! far is given out ([`calculate_with`]): right on average from the first, the values
//! finding their places with every round.

use super::direct::direct;
use super::grid::{grid, Grid};
use super::indirect::{Radiosity, Surface};
use super::scene::Scene;
use super::Target;

/// The share of the reflected light that is still spread evenly over the room after
/// each round; the last one ends the calculation.
pub const ROUNDS: [f64; 3] = [0.25, 0.05, 0.002];

/// A piece of a surface of the room with its light.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lit {
    /// Its corners: x and z of the floor plan and the height, m.
    pub corners: [[f32; 3]; 4],
    /// Into the room, length 1.
    pub normal: [f32; 3],
    /// Maintained illuminance, lx.
    pub lux: f32,
}

/// What a calculation of a room found.
#[derive(Clone, Debug, PartialEq)]
pub struct Calculation {
    pub grid: Grid,
    /// Maintained illuminance at the points of the grid, lx (0 at the points that are
    /// no part of the working plane).
    pub values: Vec<f32>,
    /// Average, smallest and largest maintained illuminance on the working plane, lx.
    pub average: f64,
    pub minimum: f64,
    pub maximum: f64,
    /// Smallest over average illuminance.
    pub uniformity: f64,
    /// The reflected light in the values on average, lx.
    pub reflected: f64,
    /// Maintained illuminance of the ceiling, the walls and the floor on average, lx.
    pub surfaces: [f64; 3],
    /// The surfaces of the room piece by piece: ceiling, floor, walls and inner walls.
    pub patches: Vec<Lit>,
    /// The working plane as bands of colour (see [`super::isolines::runs`]).
    pub bands: Vec<super::isolines::Run>,
    /// Luminous flux of the luminaires, lm, and their power, W.
    pub flux: f64,
    pub power: f64,
    /// Area of the floor, m².
    pub area: f64,
    /// Luminaires that shine in the calculation, and those left out for lack of data.
    pub lights: usize,
    pub dark: usize,
    /// A luminaire was calculated from its luminous flux alone.
    pub estimated: bool,
}

impl Calculation {
    /// Power per area of the floor, W/m².
    pub fn power_density(&self) -> f64 {
        if self.area > 0.0 { self.power / self.area } else { 0.0 }
    }

    /// Share of the average illuminance that comes straight from the luminaires.
    pub fn direct_share(&self) -> f64 {
        if self.average > 0.0 { (1.0 - self.reflected / self.average).clamp(0.0, 1.0) } else { 0.0 }
    }

    /// Whether the room reaches `target`: the illuminance on average and the uniformity.
    pub fn meets(&self, target: &Target) -> bool {
        self.average >= f64::from(target.lux) && self.uniformity >= f64::from(target.uniformity)
    }
}

/// Calculates a scene: direct light point by point and the light its surfaces reflect.
pub fn calculate(scene: &Scene) -> Calculation {
    calculate_with(scene, &|| false, &mut |_| {}).expect("nobody cancels")
}

/// Calculates a scene like [`calculate`] and gives the result so far to `partial`
/// before every round of the reflected light. `None` once `cancelled` says so; it is
/// asked many times in a round.
pub fn calculate_with(scene: &Scene, cancelled: &(dyn Fn() -> bool + Sync), partial: &mut dyn FnMut(Calculation)) -> Option<Calculation> {
    let grid = grid(scene);
    let direct = direct(scene, &grid);
    let mut room = Radiosity::new(scene);
    let result = |room: &Radiosity| {
        let reflected = room.at_points(scene, &grid, cancelled);
        (!cancelled()).then(|| sum_up(scene, &grid, &direct, &reflected, room))
    };
    if room.left() > 0.0 {
        partial(result(&room)?);
        if !room.prepare(scene, cancelled) {
            return None;
        }
        for (round, limit) in ROUNDS.into_iter().enumerate() {
            if !room.shoot(limit, cancelled) {
                return None;
            }
            if round + 1 < ROUNDS.len() {
                partial(result(&room)?);
            }
        }
    }
    result(&room)
}

/// The figures of a room from the direct and the reflected light at its points, lx as new.
fn sum_up(scene: &Scene, grid: &Grid, direct: &[f64], reflected: &[f64], room: &Radiosity) -> Calculation {
    let values: Vec<f64> = (0..grid.inside.len()).map(|i| if grid.inside[i] { (direct[i] + reflected[i]) * scene.maintenance } else { 0.0 }).collect();
    let on_plane = grid.points();
    let mean = |of: &dyn Fn(usize) -> f64| if on_plane.is_empty() { 0.0 } else { on_plane.iter().map(|&i| of(i)).sum::<f64>() / on_plane.len() as f64 };
    let average = mean(&|i| values[i]);
    let minimum = on_plane.iter().map(|&i| values[i]).fold(f64::INFINITY, f64::min);
    let minimum = if minimum.is_finite() { minimum } else { 0.0 };
    let mut c = Calculation {
        values: values.iter().map(|v| *v as f32).collect(),
        average,
        minimum,
        maximum: on_plane.iter().map(|&i| values[i]).fold(0.0, f64::max),
        uniformity: if average > 0.0 { minimum / average } else { 0.0 },
        reflected: mean(&|i| reflected[i]) * scene.maintenance,
        surfaces: [Surface::Ceiling, Surface::Wall, Surface::Floor].map(|s| room.average(s) * scene.maintenance),
        patches: room.lit(scene.maintenance),
        bands: Vec::new(),
        // An empty sum is -0.
        flux: scene.lights.iter().map(|l| f64::from(l.light.flux())).sum::<f64>() + 0.0,
        power: scene.lights.iter().map(|l| l.power).sum::<f64>() + 0.0,
        area: scene.area(),
        lights: scene.lights.len(),
        dark: scene.dark,
        estimated: scene.lights.iter().any(|l| l.estimated),
        grid: grid.clone(),
    };
    c.bands = super::isolines::runs(&c);
    c
}

#[cfg(test)]
mod tests;
