use super::*;
use crate::lighting::scene::Light;
use crate::lighting::RoomLighting;
use crate::parts::{Photometry, Shared};

/// A room of 4 × 3 m, 2.8 m high, with the values a room starts with.
fn room() -> Scene {
    Scene::new("R", vec![[0.0, 0.0], [4.0, 0.0], [4.0, 3.0], [0.0, 3.0]], 2.8, &RoomLighting::default())
}

fn light(at: [f64; 2], flux: f32, power: f64) -> Light {
    Light { item: 1, at: [at[0], at[1], 2.7], c0: [1.0, 0.0], size: [0.0; 2], round: false, light: Shared::new(Photometry::diffuse(flux)), estimated: false, power }
}

#[test]
fn the_reflected_light_is_the_flux_spread_over_the_surfaces() {
    let mut scene = room();
    scene.lights.push(light([2.0, 1.5], 2000.0, 18.0));
    // Every surface reflects half: E = Φ · ρ / (A · (1 − ρ)) = Φ / A.
    scene.reflectances = [0.5; 3];
    let surfaces = 2.0 * 12.0 + 14.0 * 2.8;
    assert!((reflected(&scene) - 2000.0 / surfaces).abs() < 1e-6);
    // The mean weighs each surface by its area.
    scene.reflectances = [0.7, 0.5, 0.2];
    let mean = (0.9 * 12.0 + 0.5 * 39.2) / surfaces;
    assert!((reflected(&scene) - 2000.0 * mean / (surfaces * (1.0 - mean))).abs() < 1e-6);
    // Black surfaces give nothing back, no luminaires no light.
    scene.reflectances = [0.0; 3];
    assert_eq!(reflected(&scene), 0.0);
    scene.reflectances = [0.7, 0.5, 0.2];
    scene.lights.clear();
    assert_eq!(reflected(&scene), 0.0);
}

#[test]
fn a_room_is_summed_up_from_its_points() {
    let mut scene = room();
    scene.lights = vec![light([1.0, 1.5], 2000.0, 18.0), light([3.0, 1.5], 2000.0, 18.0)];
    let c = calculate(&scene);
    assert_eq!((c.lights, c.dark, c.estimated), (2, 0, false));
    assert_eq!(c.values.len(), c.grid.inside.len());
    let on_plane: Vec<f64> = c.grid.points().iter().map(|&i| f64::from(c.values[i])).collect();
    assert_eq!(on_plane.len(), 35);
    let average = on_plane.iter().sum::<f64>() / 35.0;
    assert!((c.average - average).abs() < 1e-3);
    assert!((c.minimum - on_plane.iter().copied().fold(f64::INFINITY, f64::min)).abs() < 1e-3);
    assert!((c.maximum - on_plane.iter().copied().fold(0.0, f64::max)).abs() < 1e-3);
    assert!(c.minimum < c.average && c.average < c.maximum);
    assert!((c.uniformity - c.minimum / c.average).abs() < 1e-12);
    // Every point has the reflected light, with the maintenance factor in it.
    assert!((c.reflected - reflected(&scene) * scene.maintenance).abs() < 1e-9);
    assert!(c.minimum > c.reflected);
    assert!(c.direct_share() > 0.5 && c.direct_share() < 1.0);
    // 4000 lm in 12 m² could give 333 lx at best; 8 of 10 lm are maintained.
    assert!(c.average > 100.0 && c.average < 0.8 * 4000.0 / 12.0, "{}", c.average);
    assert!((c.flux - 4000.0).abs() < 1.0 && c.power == 36.0 && (c.area - 12.0).abs() < 1e-9);
    assert!((c.power_density() - 3.0).abs() < 1e-9);
    // Mirrored luminaires: mirrored light.
    for i in 0..c.values.len() {
        let mirror = (i / c.grid.nx) * c.grid.nx + (c.grid.nx - 1 - i % c.grid.nx);
        assert!((c.values[i] - c.values[mirror]).abs() < 1e-3, "{i}");
    }
}

#[test]
fn the_maintenance_factor_scales_everything() {
    let mut scene = room();
    scene.lights.push(light([2.0, 1.5], 2000.0, 18.0));
    let kept = calculate(&scene);
    scene.maintenance = 1.0;
    let new = calculate(&scene);
    assert!((kept.average - 0.8 * new.average).abs() < 1e-4);
    assert!((kept.minimum - 0.8 * new.minimum).abs() < 1e-4);
    assert!((kept.uniformity - new.uniformity).abs() < 1e-9);
    // Dark surfaces: only the direct light is left.
    scene.reflectances = [0.0; 3];
    let dark = calculate(&scene);
    assert!(dark.reflected == 0.0 && dark.average < new.average && dark.direct_share() == 1.0);
}

#[test]
fn a_result_is_held_against_what_the_room_asks_for() {
    let mut scene = room();
    scene.lights = vec![light([1.0, 0.9], 2000.0, 18.0), light([3.0, 0.9], 2000.0, 18.0), light([1.0, 2.1], 2000.0, 18.0), light([3.0, 2.1], 2000.0, 18.0)];
    let c = calculate(&scene);
    let target = |lux: f32, uniformity: f32| Target { lux, uniformity, ugr: 0.0 };
    assert!(c.meets(&target(c.average as f32 - 1.0, c.uniformity as f32 - 0.01)));
    assert!(!c.meets(&target(c.average as f32 + 1.0, 0.1)));
    assert!(!c.meets(&target(100.0, c.uniformity as f32 + 0.01)));
}

#[test]
fn a_room_without_light_or_without_points_has_zeros() {
    let mut scene = room();
    scene.dark = 2;
    let c = calculate(&scene);
    assert_eq!((c.average, c.minimum, c.maximum, c.uniformity, c.reflected, c.lights, c.dark), (0.0, 0.0, 0.0, 0.0, 0.0, 0, 2));
    assert_eq!((c.power_density(), c.direct_share()), (0.0, 0.0));
    // An inner wall over the whole room leaves no point.
    scene.blockers.push([[0.0, 0.0], [4.0, 0.0], [4.0, 3.0], [0.0, 3.0]]);
    scene.lights.push(light([2.0, 1.5], 2000.0, 18.0));
    scene.lights[0].estimated = true;
    let c = calculate(&scene);
    assert!(c.grid.points().is_empty() && c.estimated);
    assert_eq!((c.average, c.minimum, c.uniformity), (0.0, 0.0, 0.0));
}
