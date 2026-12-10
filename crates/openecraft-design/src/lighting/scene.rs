//! One room as the lighting calculation sees it: the floor plan, what stops light inside
//! it, the luminaires with their place, direction and light, and the values of the room.
//! Lengths are metres here, so that candela over a distance squared is lux. This is the
//! only reader of the room model: the modules of the calculation know a [`Scene`] only.

use super::{luminaires, RoomLighting, Source};
use crate::model::Project;
use crate::panel;
use crate::parts::{Photometry, Shared};

/// A point or a direction in the floor plan (x, z).
pub type V2 = [f64; 2];

/// A luminaire of a scene.
#[derive(Clone, Debug, PartialEq)]
pub struct Light {
    pub item: u64,
    /// Middle of its light opening: x and z in the floor plan, height above the floor, m.
    pub at: [f64; 3],
    /// Direction of its plane C0 in the floor plan (length 1). C90 lies a quarter turn
    /// counter-clockwise of it on the plan (x to the right, z towards the viewer).
    pub c0: V2,
    /// Size of its luminous area along C0 and along C90, m; 0: a point.
    pub size: V2,
    /// The luminous area is round (its diameter is `size[0]`).
    pub round: bool,
    pub light: Shared<Photometry>,
    /// Only the luminous flux of its part is known.
    pub estimated: bool,
    /// Electrical power, W.
    pub power: f64,
}

/// A room for the lighting calculation.
#[derive(Clone, Debug, PartialEq)]
pub struct Scene {
    pub name: String,
    /// Corners of the floor plan, m.
    pub outline: Vec<V2>,
    /// Height of the room, m.
    pub height: f64,
    /// Footprints of the inner walls, m: they stand from the floor to the ceiling and
    /// no light passes them.
    pub blockers: Vec<[V2; 4]>,
    pub lights: Vec<Light>,
    /// Luminaires that are left out because nothing is known of their light.
    pub dark: usize,
    /// Height of the working plane above the floor, m.
    pub plane: f64,
    /// Strip along the walls that is no part of the working plane, m.
    pub wall_zone: f64,
    /// Reflectances of the ceiling, the walls and the floor.
    pub reflectances: [f64; 3],
    pub maintenance: f64,
    /// Distance of the points, m; 0: by the size of the room.
    pub spacing: f64,
}

const MM: f64 = 0.001;

fn m(q: [f32; 2]) -> V2 {
    [f64::from(q[0]) * MM, f64::from(q[1]) * MM]
}

impl Scene {
    /// An empty room of the outline and height given (m) with the values of `l`.
    pub fn new(name: &str, outline: Vec<V2>, height: f64, l: &RoomLighting) -> Scene {
        Scene {
            name: name.into(),
            outline,
            height,
            blockers: Vec::new(),
            lights: Vec::new(),
            dark: 0,
            plane: f64::from(l.plane) * MM,
            wall_zone: f64::from(l.wall_zone) * MM,
            reflectances: [l.ceiling, l.walls, l.floor].map(f64::from),
            maintenance: f64::from(l.maintenance),
            spacing: f64::from(l.grid) * MM,
        }
    }

    /// Area of the floor, m².
    pub fn area(&self) -> f64 {
        let n = self.outline.len();
        (0..n).map(|i| (self.outline[i], self.outline[(i + 1) % n])).map(|(a, b)| a[0] * b[1] - b[0] * a[1]).sum::<f64>().abs() / 2.0
    }

    /// A number that changes with anything the calculation reads: the same scene, the
    /// same result.
    pub fn key(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        let mut put = |v: f64| v.to_bits().hash(&mut h);
        self.outline.iter().chain(self.blockers.iter().flatten()).flatten().for_each(|v| put(*v));
        [self.height, self.plane, self.wall_zone, self.maintenance, self.spacing].into_iter().chain(self.reflectances).for_each(&mut put);
        [self.outline.len(), self.blockers.len(), self.lights.len(), self.dark].into_iter().for_each(|n| put(n as f64));
        for l in &self.lights {
            l.at.iter().chain(&l.c0).chain(&l.size).for_each(|v| put(*v));
            put(l.power + if l.round { 0.5 } else { 0.0 });
            let p = &l.light;
            put(f64::from(p.symmetry as u8) + (p.c.len() * 1000 + p.gamma.len()) as f64 * 8.0);
            p.c.iter().chain(&p.gamma).chain(&p.cd).for_each(|v| put(f64::from(*v)));
        }
        h.finish()
    }

    /// Length of the walls around the room, m.
    pub fn perimeter(&self) -> f64 {
        let n = self.outline.len();
        (0..n).map(|i| (self.outline[i], self.outline[(i + 1) % n])).map(|(a, b)| (b[0] - a[0]).hypot(b[1] - a[1])).sum()
    }
}

/// Room `ri` of the project as a scene; `None` if it is no room.
pub fn scene(prj: &Project, ri: usize) -> Option<Scene> {
    let e = prj.layout.enclosures.get(ri).filter(|e| e.is_room())?;
    let mut scene = Scene::new(&e.name, panel::outline(e).into_iter().map(m).collect(), f64::from(e.height) * MM, &e.lighting);
    scene.blockers = e.inner_walls.iter().map(|w| panel::inner_footprint(w).map(m)).collect();
    for l in luminaires(prj, ri) {
        let Some(light) = l.light else {
            scene.dark += 1;
            continue;
        };
        let turn = f64::from(l.turn).to_radians();
        // On the ceiling C0 follows the turn of the item, clockwise on the plan; on a
        // wall it points into the room.
        let c0 = l.facing.map_or([turn.cos(), turn.sin()], |n| [f64::from(n[0]), f64::from(n[1])]);
        let area = &light.luminous;
        let size = if l.suspension.is_none() {
            // On a wall the luminous area stands upright: a point on the plan.
            [0.0; 2]
        } else if area.c0 > 0.0 {
            [area.c0, if area.c90 > 0.0 { area.c90 } else { area.c0 }]
        } else if (l.turn / 90.0).round() as i32 % 2 == 0 {
            // No luminous area in its data: the footprint of the item, as it is turned.
            l.size
        } else {
            [l.size[1], l.size[0]]
        };
        scene.lights.push(Light {
            item: l.item,
            at: [f64::from(l.at[0]) * MM, f64::from(l.at[1]) * MM, f64::from(l.height) * MM],
            c0,
            size: m(size),
            round: area.round && l.suspension.is_some(),
            light,
            estimated: l.source == Source::Flux,
            power: f64::from(l.power),
        });
    }
    Some(scene)
}

#[cfg(test)]
mod tests;
