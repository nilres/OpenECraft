use super::*;
use crate::lighting::indirect::{patches, Surface};
use crate::lighting::scene::{self, Kind};
use crate::lighting::tests::place;
use crate::lighting::{check_room, result};
use crate::model::panel::{RoofShape, SitePlace};
use crate::panel::buildings as bld;
use crate::panel::rooms::WINDOW_SIZE;

const UP: V3 = [0.0, 0.0, 1.0];

/// A room of `w` × `d` × `h` metres by day, its ceiling, walls and floor of `reflectances`.
fn room(w: f64, d: f64, h: f64, reflectances: [f64; 3]) -> Scene {
    let mut s = Scene::new("R", vec![[0.0, 0.0], [w, 0.0], [w, d], [0.0, d]], h, &RoomLighting::default());
    s.reflectances = reflectances;
    s.maintenance = 1.0;
    s.sky = Some(Sky::Overcast);
    s
}

/// A window in the wall along x at z = 0, from `a` to `b` along x and from `sill` up to `top`.
fn in_wall(a: f64, b: f64, sill: f64, top: f64, passes: f64) -> Window {
    Window { id: 1, corners: [[a, 0.0, sill], [b, 0.0, sill], [b, 0.0, top], [a, 0.0, top]], normal: [0.0, 1.0, 0.0], passes, open: true }
}

/// A window in a flat roof at height `h`, from `lo` to `hi` on the floor plan.
fn in_roof(lo: [f64; 2], hi: [f64; 2], h: f64, passes: f64) -> Window {
    Window { id: 2, corners: [[lo[0], lo[1], h], [hi[0], lo[1], h], [hi[0], hi[1], h], [lo[0], hi[1], h]], normal: [0.0, 0.0, -1.0], passes, open: true }
}

/// What window `w` gives a small area at `p` facing `n`, summed over the directions the
/// area looks in: another way to the same number than the cells of the window.
fn by_directions(sky: Sky, w: &Window, p: V3, n: V3) -> f64 {
    const BANDS: usize = 720;
    const TURNS: usize = 2880;
    let (rise, turn) = (PI / BANDS as f64, 2.0 * PI / TURNS as f64);
    let (u, v) = (sub(w.corners[1], w.corners[0]), sub(w.corners[3], w.corners[0]));
    let mut sum = 0.0;
    for band in 0..BANDS {
        let elevation = -PI / 2.0 + (band as f64 + 0.5) * rise;
        let (up, flat) = (elevation.sin(), elevation.cos());
        for k in 0..TURNS {
            let around = (k as f64 + 0.5) * turn;
            let d = [flat * around.cos(), flat * around.sin(), up];
            let (toward, onto) = (dot(n, d), dot(w.normal, d));
            if toward <= 0.0 || onto >= 0.0 {
                continue;
            }
            let t = dot(w.normal, sub(w.corners[0], p)) / onto;
            let hit = sub([0, 1, 2].map(|i| p[i] + t * d[i]), w.corners[0]);
            let (s, r) = (dot(hit, u) / dot(u, u), dot(hit, v) / dot(v, v));
            if t > 0.0 && (0.0..=1.0).contains(&s) && (0.0..=1.0).contains(&r) {
                sum += sky.radiance(up) / PI * toward * flat * rise * turn;
            }
        }
    }
    sum * w.passes
}

#[test]
fn the_open_sky_gives_a_plane_under_it_all_of_its_light() {
    for sky in [Sky::Overcast, Sky::Even] {
        assert!((outside(sky, UP) - 100.0).abs() < 0.01, "{sky:?}: {}", outside(sky, UP));
        // Facing down a plane sees the ground only.
        assert!((outside(sky, [0.0, 0.0, -1.0]) - 100.0 * GROUND).abs() < 0.01);
    }
    // A wall under the overcast sky gets 39.6 % from the sky and half of what the ground sends back.
    let wall = outside(Sky::Overcast, [1.0, 0.0, 0.0]);
    assert!((wall - (39.6 + 50.0 * GROUND)).abs() < 0.05, "{wall}");
    assert!((outside(Sky::Even, [0.0, 1.0, 0.0]) - (50.0 + 50.0 * GROUND)).abs() < 0.01);
    // A point of a hall whose whole roof is open: all of the sky but its rim.
    let mut hall = room(60.0, 60.0, 3.0, [0.0; 3]);
    hall.windows.push(in_roof([0.0, 0.0], [60.0, 60.0], 3.0, 1.0));
    let middle = from_sky(&hall, Sky::Overcast, [30.0, 30.0, 0.75], UP);
    assert!(middle > 99.5 && middle < 100.0, "{middle}");
}

#[test]
fn an_opening_under_an_even_sky_has_the_closed_form_of_its_share() {
    // Below a corner of a roof opening of a × b at the height h above the point.
    let (a, b, h) = (1.5, 2.0, 2.0);
    let mut s = room(6.0, 6.0, 2.75, [0.0; 3]);
    s.windows.push(in_roof([2.0, 2.0], [2.0 + a, 2.0 + b], 2.75, 1.0));
    let (ra, rb) = (a.hypot(h), b.hypot(h));
    let share = (a / ra * (b / ra).atan() + b / rb * (a / rb).atan()) / (2.0 * PI);
    let got = from_sky(&s, Sky::Even, [2.0, 2.0, 0.75], UP);
    assert!((got - 100.0 * share).abs() < 1e-9, "{got} for {}", 100.0 * share);
    // In front of a lower corner of a window of w × h whose sill is level with the point, d away.
    let (w, h, d): (f64, f64, f64) = (2.0, 1.5, 1.2);
    let mut s = room(6.0, 6.0, 2.75, [0.0; 3]);
    s.windows.push(in_wall(1.0, 1.0 + w, 0.75, 0.75 + h, 1.0));
    let far = d.hypot(h);
    let share = ((w / d).atan() - d / far * (w / far).atan()) / (2.0 * PI);
    let got = from_sky(&s, Sky::Even, [1.0, d, 0.75], UP);
    assert!((got - 100.0 * share).abs() < 1e-9, "{got} for {}", 100.0 * share);
}

#[test]
fn the_overcast_sky_through_a_window_is_what_the_directions_sum_up_to() {
    let mut s = room(6.0, 5.0, 2.8, [0.0; 3]);
    // A window in a wall, one in a flat roof and one in a slope.
    let slope = Window { id: 3, corners: [[4.0, 3.0, 2.0], [5.0, 3.0, 2.0], [5.0, 4.0, 2.7], [4.0, 4.0, 2.7]], normal: [0.0, 0.7 / 1.49f64.sqrt(), -1.0 / 1.49f64.sqrt()], passes: 0.7, open: true };
    s.windows = vec![in_wall(2.0, 4.0, 0.9, 2.1, 0.5), in_roof([1.0, 2.0], [2.0, 3.5], 2.8, 0.6), slope];
    for p in [[3.0, 0.6, 0.75], [3.0, 2.5, 0.75], [0.7, 4.3, 0.75], [1.5, 2.7, 0.75], [5.2, 1.0, 0.0]] {
        for w in &s.windows {
            let (cells, directions) = (through(&s, Sky::Overcast, w, p, UP), by_directions(Sky::Overcast, w, p, UP));
            assert!((cells - directions).abs() <= 0.01 * directions + 0.002, "window {} at {p:?}: {cells} and {directions}", w.id);
        }
    }
    // The ceiling sees the ground through the wall window, a wall both.
    for (p, n) in [([3.0, 2.0, 2.8 - 1e-4], [0.0, 0.0, -1.0]), ([3.0, 5.0 - 1e-4, 1.4], [0.0, -1.0, 0.0])] {
        let (cells, directions) = (through(&s, Sky::Overcast, &s.windows[0], p, n), by_directions(Sky::Overcast, &s.windows[0], p, n));
        assert!(cells > 0.0 && (cells - directions).abs() <= 0.01 * directions + 0.002, "{p:?}: {cells} and {directions}");
    }
    // Behind a shelf nothing of the wall window is seen; the roof window still shines.
    s.solids.push(scene::Solid::at([3.0, 0.3], [1.0, 0.0], [3.0, 0.2], 0.0, 2.8, 0.5));
    assert_eq!(through(&s, Sky::Overcast, &s.windows[0], [3.0, 2.5, 0.75], UP), 0.0);
    assert!(through(&s, Sky::Overcast, &s.windows[1], [3.0, 2.5, 0.75], UP) > 0.0);
}

#[test]
fn darker_glass_lowers_every_value_by_its_share() {
    let lit = |passes: f64| {
        let mut s = room(5.0, 4.0, 2.8, [0.7, 0.5, 0.2]);
        s.windows.push(in_wall(1.5, 3.5, 0.9, 2.1, passes));
        result::calculate(&s)
    };
    let (clear, tinted) = (lit(0.6), lit(0.3));
    assert!(clear.kind == Kind::Daylight && clear.glare.is_none() && clear.lights == 0 && clear.average > 0.5, "{} %", clear.average);
    for i in clear.grid.points() {
        assert!((f64::from(tinted.values[i]) - 0.5 * f64::from(clear.values[i])).abs() < 1e-4, "{} and {}", tinted.values[i], clear.values[i]);
    }
    assert!((tinted.average - 0.5 * clear.average).abs() < 1e-6 && (tinted.median - 0.5 * clear.median).abs() < 1e-6);
}

#[test]
fn what_comes_in_through_a_window_lands_in_the_room() {
    let mut s = room(5.0, 4.0, 2.8, [0.7, 0.5, 0.2]);
    s.windows = vec![in_wall(1.5, 3.5, 0.9, 2.1, 0.5), in_roof([3.0, 2.0], [4.0, 3.0], 2.8, 0.4)];
    let all = patches(&s);
    let landed = |s: &Scene| first_light(s, Sky::Overcast, &all).iter().zip(&all).map(|(e, p)| e * p.area).sum::<f64>();
    let entering = outside(Sky::Overcast, [0.0, -1.0, 0.0]) * 2.0 * 1.2 * 0.5 + 100.0 * 1.0 * 0.4;
    assert!((landed(&s) - entering).abs() < 1e-4 * entering, "{} of {entering}", landed(&s));
    // The places of the patches alone come close to it.
    let wall = &s.windows[0];
    let raw: f64 = all.iter().map(|p| through(&s, Sky::Overcast, wall, [0, 1, 2].map(|k| p.centre[k] + p.normal[k] * 1e-4), p.normal) * p.area).sum();
    let of_wall = outside(Sky::Overcast, [0.0, -1.0, 0.0]) * 2.0 * 1.2 * 0.5;
    assert!((raw - of_wall).abs() < 0.1 * of_wall, "{raw} of {of_wall}");
    // A window to another room lets no daylight in.
    s.windows.iter_mut().for_each(|w| w.open = false);
    assert_eq!(landed(&s), 0.0);
}

#[test]
fn a_room_without_a_window_to_the_sky_is_dark() {
    let mut s = room(4.0, 3.0, 2.8, [0.7, 0.5, 0.2]);
    let dark = result::calculate(&s);
    assert!(dark.kind == Kind::Daylight && dark.maximum == 0.0 && dark.average == 0.0 && dark.median == 0.0);
    s.windows.push(Window { open: false, ..in_wall(1.0, 3.0, 0.9, 2.1, 0.5) });
    assert_eq!(result::calculate(&s).maximum, 0.0);
    assert!(!meets(&dark, 2.0) && share_above(&dark, 0.1) == 0.0);
}

#[test]
fn the_surfaces_of_a_room_send_daylight_deeper_into_it() {
    let lit = |reflectances: [f64; 3]| {
        let mut s = room(4.0, 6.0, 2.8, reflectances);
        s.windows.push(in_wall(1.0, 3.0, 0.9, 2.1, 0.5));
        (result::calculate(&s), s)
    };
    let ((black, scene), (white, _)) = (lit([0.0; 3]), lit([0.8, 0.6, 0.3]));
    // Without reflected light a value is what the point sees of the sky.
    for i in black.grid.points() {
        let q = black.grid.point(i);
        assert!((f64::from(black.values[i]) - from_sky(&scene, Sky::Overcast, [q[0], q[1], scene.plane], UP)).abs() < 1e-4);
    }
    assert!(black.reflected == 0.0 && white.reflected > 0.1, "{}", white.reflected);
    // Near the window the sky does it, at the back of the room mostly the walls.
    let at_back = |c: &Calculation| c.grid.points().into_iter().filter(|&i| c.grid.point(i)[1] > 5.0).map(|i| f64::from(c.values[i])).fold(f64::INFINITY, f64::min);
    assert!(at_back(&white) > 1.5 * at_back(&black), "{} and {}", at_back(&white), at_back(&black));
    // A room lit from one side: most of it has less than the average.
    assert!(white.median < white.average && white.minimum < white.median && white.median < white.maximum);
    assert!((share_above(&white, white.median) - 0.5).abs() < 0.1 && share_above(&white, 0.0) == 1.0 && share_above(&white, white.maximum + 1.0) == 0.0);
    assert!(meets(&white, white.median as f32 - 0.01) && !meets(&white, white.average.max(white.median + 0.1) as f32 + 0.5));
}

#[test]
fn glass_reflects_less_than_the_wall_it_lies_in() {
    let mut s = room(4.0, 3.0, 2.8, [0.7, 0.5, 0.2]);
    let plain = patches(&s);
    s.windows = vec![in_wall(0.0, 4.0, 0.0, 2.8, 0.5), in_roof([0.0, 0.0], [4.0, 1.5], 2.8, 0.5)];
    let glazed = patches(&s);
    assert_eq!(plain.len(), glazed.len());
    let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
    for (p, g) in plain.iter().zip(&glazed) {
        let in_window_wall = g.surface == Surface::Wall && g.normal[1] > 0.5;
        let under_roof_window = g.surface == Surface::Ceiling && g.corners.iter().all(|c| c[1] <= 1.5 + 1e-9);
        let beside = g.surface == Surface::Ceiling && g.corners.iter().all(|c| c[1] >= 1.5 - 1e-9);
        if in_window_wall || under_roof_window {
            assert!(near(g.reflectance, PANE), "{:?}: {}", g.surface, g.reflectance);
        } else if g.surface != Surface::Ceiling || beside {
            assert!(near(g.reflectance, p.reflectance), "{:?}: {}", g.surface, g.reflectance);
        } else {
            assert!(g.reflectance > PANE && g.reflectance < p.reflectance);
        }
    }
}

/// A building with one level and two rooms behind each other along z, wall to wall.
fn floor() -> (Project, [usize; 2]) {
    let mut prj = Project::default();
    let b = bld::add_building(&mut prj, "+B1").unwrap();
    let level = prj.layout.buildings[b].levels[0].id;
    let (mut z, mut rooms) = (0.0, [0; 2]);
    for (i, depth) in [4000.0, 3000.0].into_iter().enumerate() {
        let ri = bld::add_room(&mut prj, &format!("+R{}", i + 1), Some(level)).unwrap();
        let e = &mut prj.layout.enclosures[ri];
        (e.width, e.depth) = (6000.0, depth);
        e.site = Some(SitePlace { x: 0.0, z, angle: 0.0 });
        z += depth + 2.0 * e.wall();
        rooms[i] = ri;
    }
    (prj, rooms)
}

#[test]
fn the_windows_of_a_room_are_found_with_their_glass() {
    let (mut prj, [front, _]) = floor();
    assert!(panes(&prj, front).is_empty() && windows(&prj, front).is_empty());
    let out = panel::add_opening(&mut prj, front, Opening::Window, Face::Wall(0), Some(1000.0), None, None).unwrap();
    let between = panel::add_opening(&mut prj, front, Opening::Window, Face::Wall(2), None, None, None).unwrap();
    panel::add_opening(&mut prj, front, Opening::Door, Face::Wall(1), None, None, None).unwrap();
    let found = panes(&prj, front);
    assert_eq!(found.iter().map(|p| (p.id, p.wall, p.open)).collect::<Vec<_>>(), [(out, 1, true), (between, 3, false)]);
    let p = &found[0];
    assert_eq!((p.size, p.transmittance, p.frame, p.typed), ([WINDOW_SIZE.0, WINDOW_SIZE.1], TRANSMITTANCE, FRAME, [false; 2]));
    // The opening stands in its wall, as wide and as high as the window, and looks into the room.
    let height = |k: usize| p.corners[k][2];
    assert!((height(0) - 0.9).abs() < 1e-6 && (height(2) - 2.1).abs() < 1e-6 && (len(sub(p.corners[1], p.corners[0])) - 1.2).abs() < 1e-6);
    let e = &prj.layout.enclosures[front];
    let middle = [f64::from(e.width) / 2000.0, f64::from(e.depth) / 2000.0, 1.0];
    assert!(dot(p.normal, sub(middle, p.corners[0])) > 0.0 && p.normal[2] == 0.0);
    // The glass takes its share, the frame and the dirt theirs.
    let w = &windows(&prj, front)[0];
    assert!((w.passes - 0.7 * 0.7 * 0.9).abs() < 1e-6 && w.open && w.id == out, "{}", w.passes);
    // A part says what its glass passes; typed values go before it.
    crate::lighting::tests::lamp(&mut prj, "T.WINDOW", |part| part.tech_data = "Light transmittance: 80 %\nFrame share: 0,2".into());
    prj.layout.enclosures[front].items.iter_mut().find(|i| i.id == out).unwrap().part = "T.WINDOW".into();
    let glass = |prj: &Project| panes(prj, front).into_iter().find(|p| p.id == out).map(|p| (p.transmittance, p.frame, p.typed)).unwrap();
    assert_eq!(glass(&prj), (0.8, 0.2, [false; 2]));
    set_glazing(&mut prj, out, Some(0.5), None, false).unwrap();
    assert_eq!(glass(&prj), (0.5, 0.2, [true, false]));
    set_glazing(&mut prj, out, None, Some(0.0), false).unwrap();
    assert_eq!(glass(&prj), (0.5, 0.0, [true, true]));
    assert_eq!(prj.layout.enclosures[front].glazings.len(), 1);
    set_glazing(&mut prj, out, None, Some(0.1), true).unwrap();
    assert_eq!(glass(&prj), (0.8, 0.1, [false, true]));
    set_glazing(&mut prj, out, None, None, true).unwrap();
    assert!(glass(&prj) == (0.8, 0.2, [false; 2]) && prj.layout.enclosures[front].glazings.is_empty());
    for (transmittance, frame) in [(Some(0.0), None), (Some(1.2), None), (None, Some(1.0)), (None, Some(-0.1)), (Some(f32::NAN), None)] {
        assert!(set_glazing(&mut prj, out, transmittance, frame, false).is_err(), "{transmittance:?} {frame:?}");
    }
    assert!(set_glazing(&mut prj, 999_999, Some(0.5), None, false).is_err());
}

#[test]
fn a_room_by_day_has_the_sky_and_no_luminaires() {
    let (mut prj, [front, back]) = floor();
    place(&mut prj, front, "GEN.LAMP-CEILING-LED", [3000.0, 2000.0]);
    panel::add_opening(&mut prj, front, Opening::Window, Face::Wall(0), None, Some((2400.0, 1400.0)), None).unwrap();
    let (night, day) = (scene::scene(&prj, front).unwrap(), scene::daylight(&prj, front).unwrap());
    assert!(night.sky.is_none() && night.kind() == Kind::Normal && night.lights.len() == 1 && night.windows.len() == 1);
    assert!(day.sky == Some(Sky::Overcast) && day.kind() == Kind::Daylight && day.lights.is_empty() && day.maintenance == 1.0 && day.glare_limit == 0.0);
    assert!(night.key() != day.key() && scene::of_kind(&prj, front, Kind::Daylight).unwrap() == day && scene::emergency(&prj, front).unwrap().kind() == Kind::Emergency);
    let c = calculate(&prj, front).unwrap();
    assert!(c.kind == Kind::Daylight && c.average > 1.0 && c.maximum < 25.0 && c.minimum > 0.0, "{} to {} %, {} on average", c.minimum, c.maximum, c.average);
    // Dirtier glass, less light; the room behind has no window.
    prj.layout.enclosures[front].lighting.glass_dirt = 0.45;
    let dirty = calculate(&prj, front).unwrap();
    assert!((dirty.average - 0.5 * c.average).abs() < 1e-3 * c.average, "{} and {}", dirty.average, c.average);
    assert_eq!(calculate(&prj, back).unwrap().maximum, 0.0);
    assert!(calculate(&prj, 99).is_none());
}

#[test]
fn a_roof_window_lights_the_room_under_it() {
    let (mut prj, [front, _]) = floor();
    roofs::add_roof(&mut prj, 0, RoofShape::Flat).unwrap();
    let id = roofs::add_window(&mut prj, 0, 0, Some([3000.0, 2000.0])).unwrap();
    // A roof above the ceiling is not seen from the room; one that lies on it is.
    assert!(panes(&prj, front).is_empty());
    prj.layout.buildings[0].roofs[0].eaves = prj.layout.enclosures[front].height;
    let found = panes(&prj, front);
    assert_eq!(found.len(), 1, "{found:?}");
    let p = &found[0];
    assert!(p.id == id && p.wall == 0 && p.open && p.normal[2] < -0.99 && p.transmittance == TRANSMITTANCE, "{p:?}");
    set_glazing(&mut prj, id, Some(0.9), Some(0.05), false).unwrap();
    let w = &prj.layout.buildings[0].roofs[0].windows[0];
    assert_eq!((w.transmittance, w.frame), (Some(0.9), Some(0.05)));
    let c = calculate(&prj, front).unwrap();
    // Brightest below the window, and there far more than a wall window of its size gives.
    let brightest = c.grid.points().into_iter().max_by(|a, b| c.values[*a].total_cmp(&c.values[*b])).map(|i| c.grid.point(i)).unwrap();
    assert!((brightest[0] - 3.0).abs() < 0.8 && (brightest[1] - 2.0).abs() < 0.8 && c.maximum > 2.0, "{brightest:?}: {} %", c.maximum);
    set_glazing(&mut prj, id, None, None, true).unwrap();
    assert_eq!(prj.layout.buildings[0].roofs[0].windows[0].transmittance, None);
}

#[test]
fn the_daylight_factor_asked_for_is_that_of_the_use_or_typed() {
    let office = RoomLighting { usage: "office".into(), ..Default::default() };
    assert_eq!(target(&office), 2.0);
    assert_eq!(target(&RoomLighting { daylight: 3.5, ..office.clone() }), 3.5);
    assert_eq!(target(&RoomLighting { usage: "corridor".into(), ..Default::default() }), 0.0);
    assert_eq!(target(&RoomLighting::default()), 0.0);
    assert_eq!(target(&RoomLighting { daylight: 1.0, ..Default::default() }), 1.0);
    let (mut prj, [front, back]) = floor();
    assert!(rooms(&prj).is_empty());
    prj.layout.enclosures[back].lighting.usage = "bedroom".into();
    prj.layout.enclosures[front].lighting.usage = "storeroom".into();
    assert_eq!(rooms(&prj), [back]);
    let e = &prj.layout.enclosures[front];
    for bad in [RoomLighting { daylight: -1.0, ..office.clone() }, RoomLighting { daylight: 101.0, ..office.clone() }, RoomLighting { glass_dirt: 0.0, ..office.clone() }, RoomLighting { glass_dirt: 1.1, ..office.clone() }] {
        assert!(check_room(e, &bad).is_err(), "{bad:?}");
    }
    assert!(check_room(e, &RoomLighting { daylight: 5.0, glass_dirt: 1.0, ..office }).is_ok());
    assert_eq!([0.0, 0.44, 2.449, 9.94, 9.96, 14.4].map(written), ["0.0", "0.4", "2.4", "9.9", "10", "14"]);
}
