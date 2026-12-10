//! The result of a lighting calculation of a room: the maintained illuminance at the
//! points of its working plane and the figures that sum it up.
//!
//! **Reflected light** is one value for the whole room so far: the luminous flux of
//! all luminaires, reflected again and again by surfaces of the mean reflectance ρ of
//! the room, spread evenly over them: E = Φ · ρ / (A · (1 − ρ)) with A the area of
//! ceiling, walls and floor. It is right on average and blind to where the light lands;
//! the radiosity of a later step replaces it.

use super::direct::direct;
use super::grid::{grid, Grid};
use super::scene::Scene;
use super::Target;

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
    /// The reflected light in the values, lx.
    pub reflected: f64,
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

/// The reflected light of a scene as one value, lx as new (see the module).
pub fn reflected(scene: &Scene) -> f64 {
    let (floor, walls) = (scene.area(), scene.perimeter() * scene.height);
    let surfaces = 2.0 * floor + walls;
    if surfaces <= 0.0 {
        return 0.0;
    }
    let [ceiling, wall, ground] = scene.reflectances;
    let mean = ((ceiling + ground) * floor + wall * walls) / surfaces;
    let flux: f64 = scene.lights.iter().map(|l| f64::from(l.light.flux())).sum();
    flux * mean / (surfaces * (1.0 - mean).max(0.01))
}

/// Calculates a scene: direct light point by point and the reflected light on average.
pub fn calculate(scene: &Scene) -> Calculation {
    let grid = grid(scene);
    let reflected = reflected(scene) * scene.maintenance;
    let values: Vec<f64> = direct(scene, &grid).into_iter().zip(&grid.inside).map(|(e, inside)| if *inside { e * scene.maintenance + reflected } else { 0.0 }).collect();
    let on_plane: Vec<f64> = values.iter().zip(&grid.inside).filter(|(_, inside)| **inside).map(|(v, _)| *v).collect();
    let average = if on_plane.is_empty() { 0.0 } else { on_plane.iter().sum::<f64>() / on_plane.len() as f64 };
    let minimum = on_plane.iter().copied().fold(f64::INFINITY, f64::min);
    let minimum = if minimum.is_finite() { minimum } else { 0.0 };
    Calculation {
        values: values.iter().map(|v| *v as f32).collect(),
        average,
        minimum,
        maximum: on_plane.iter().copied().fold(0.0, f64::max),
        uniformity: if average > 0.0 { minimum / average } else { 0.0 },
        reflected,
        flux: scene.lights.iter().map(|l| f64::from(l.light.flux())).sum(),
        power: scene.lights.iter().map(|l| l.power).sum(),
        area: scene.area(),
        lights: scene.lights.len(),
        dark: scene.dark,
        estimated: scene.lights.iter().any(|l| l.estimated),
        grid,
    }
}

#[cfg(test)]
mod tests;
