//! Layout spaces: each an enclosure with what is mounted on its plate.

use super::{device, Export};
use crate::e3d::{self, bounds, turned, Mesh, Model, Part};
use crate::import::r2;
use crate::manifest::{bare, Function, Space};
use openecraft_import::model::{Enclosure, LossKind, Mounted};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

/// Classes of objects in a layout.
const DUCT: u32 = 173;
const BUSBAR: u32 = 174;
const RAIL: u32 = 178;
const CABINET: u32 = 179;
const ITEM: u32 = 180;
/// Categories of what a cabinet is made of: housing, walls and doors, frame, hinges and locks, other parts.
const OF_CABINET: [u32; 5] = [15000, 15100, 15102, 15103, 15104];
const PLINTH: [u32; 2] = [15100, 5];
/// Category of an item that is placed for a function.
const PLACED: u32 = 8;
/// What a mounting plate is called in the languages of the program.
const PLATE: [&str; 5] = ["montageplatte", "mounting plate", "placa de montaje", "plaque de montage", "piastra di montaggio"];
/// A plinth reaches into the bottom of the cabinet by less than this (mm).
const INTO_BOTTOM: f64 = 10.0;
const MOST_TRIANGLES: usize = 200_000;
const ASKEW: &str = "3D model of a part that is mounted at an angle";

type Box3 = ([f64; 3], [f64; 3]);

/// The plate seen from its front.
#[derive(Clone, Copy)]
struct View {
    across: usize,
    up: usize,
    normal: usize,
    /// Right is towards larger values.
    right: bool,
    /// The front is towards smaller values.
    low: bool,
}

impl View {
    /// Up is the last of the other axes, right what makes the normal point to the viewer.
    fn new(normal: usize, low: bool) -> View {
        let (across, up) = [(1, 2), (0, 2), (0, 1)][normal];
        let cyclic = (up + 1) % 3 == normal;
        View { across, up, normal, right: cyclic != low, low }
    }

    /// A direction as right, up, towards the viewer.
    fn of(&self, v: [f64; 3]) -> [f64; 3] {
        let sign = |positive: bool| if positive { 1.0 } else { -1.0 };
        [sign(self.right) * v[self.across], v[self.up], sign(!self.low) * v[self.normal]]
    }

    /// Quarter turns clockwise.
    fn turns(&self, part: &Part) -> usize {
        let [x, y, _] = self.of(turned(&part.place, [1.0, 0.0, 0.0]));
        if x.abs() < 1e-6 && y.abs() < 1e-6 { 0 } else { (f64::atan2(-y, x).to_degrees() / 90.0).round().rem_euclid(4.0) as usize }
    }

    /// Width, height, depth of a box.
    fn size(&self, b: &Box3) -> [f64; 3] {
        [self.across, self.up, self.normal].map(|i| b.1[i] - b.0[i])
    }
}

/// The faces of a part as the model of its article: not turned, from the corner nearest the origin.
fn model(mesh: &Mesh, part: &Part, view: View, turns: usize) -> Result<Mesh, &'static str> {
    if mesh.triangles.len() > MOST_TRIANGLES {
        return Err("3D model of a part, too large");
    }
    let seen = |c: u32| (0..turns).fold(view.of(turned(&part.place, mesh.corners[c as usize])), |[x, y, z], _| [-y, x, z]);
    let Some((least, _)) = bounds(mesh.triangles.iter().flatten().map(|&c| seen(c))) else { return Err("3D model of a part without faces") };
    let mut out = Mesh::default();
    let mut known: BTreeMap<[i64; 3], u32> = BTreeMap::new();
    for t in &mesh.triangles {
        let corners = t.map(|c| {
            let v = seen(c);
            let key: [i64; 3] = std::array::from_fn(|i| ((v[i] - least[i]) * 1e4).round() as i64);
            *known.entry(key).or_insert_with(|| {
                out.corners.push(key.map(|k| k as f64 / 1e4));
                out.corners.len() as u32 - 1
            })
        });
        // (Corners that fall together leave no face.)
        if corners[0] != corners[1] && corners[1] != corners[2] && corners[0] != corners[2] {
            out.triangles.push(corners);
        }
    }
    if out.triangles.is_empty() {
        return Err("3D model of a part without faces");
    }
    // The box of a part that is turned by other than quarter turns is larger: the model would be stretched to it.
    let [w, h, d] = part.bounds.map_or([0.0; 3], |b| view.size(&b));
    let size = if turns.is_multiple_of(2) { [w, h, d] } else { [h, w, d] };
    let most = bounds(out.corners.iter().copied()).map_or([0.0; 3], |b| b.1);
    if (0..3).any(|i| (most[i] - size[i]).abs() > (0.02 * size[i]).max(1.0)) {
        return Err(ASKEW);
    }
    Ok(out)
}

/// What a mesh looks like, however its corners are numbered.
fn shape(mesh: &Mesh) -> Vec<[[u64; 3]; 3]> {
    let mut out: Vec<_> = mesh.triangles.iter().map(|t| {
        let mut corners = t.map(|c| mesh.corners[c as usize].map(f64::to_bits));
        corners.sort_unstable();
        corners
    }).collect();
    out.sort_unstable();
    out
}

/// The model of an article, while all that show it look the same.
#[derive(Default)]
struct Shown {
    model: Mesh,
    shape: Vec<[[u64; 3]; 3]>,
    several: bool,
    askew: bool,
}

type Models = BTreeMap<String, Shown>;

/// A part of a layout with its object and its box.
type Object<'a> = (&'a Part, Option<&'a Function>, Box3);

fn is(object: &Object, classes: &[u32]) -> bool {
    object.1.is_some_and(|f| classes.contains(&f.class))
}

fn is_plinth(object: &Object) -> bool {
    object.1.is_some_and(|f| f.class == ITEM && f.definition[..2] == PLINTH)
}

impl Export<'_> {
    pub(super) fn spaces(&mut self) {
        let m = self.m;
        let mut models = Models::new();
        for space in &m.spaces {
            let Some(bytes) = space.file.as_deref().and_then(|f| self.files.get(f)) else {
                self.report.find(LossKind::Missing, "layout space without a 3D file", &space.name);
                continue;
            };
            match e3d::read(bytes) {
                Ok(model) => self.space(space, &model, &mut models),
                Err(why) => self.report.find(LossKind::Missing, "layout space whose 3D file cannot be read", format!("{} ({why})", space.name)),
            }
        }
        for (number, shown) in models {
            if shown.askew {
                self.report.find(LossKind::Missing, ASKEW, number);
                continue;
            }
            if shown.several {
                self.report.find(LossKind::Missing, "3D model of a part with several shapes", number);
                continue;
            }
            // (One the source has as data of the part stays.)
            if let Some(part) = self.out.parts.get_mut(&number).filter(|p| p["model_3d"].is_null()) {
                part["model_3d"] = json!({ "vertices": shown.model.corners, "triangles": shown.model.triangles });
            }
        }
    }

    fn space(&mut self, space: &Space, model: &Model, models: &mut Models) {
        let m = self.m;
        let objects: Vec<Object> = model.parts.iter().filter_map(|p| {
            let id = p.object.and_then(|(class, number)| Some((u32::try_from(class).ok()?, u64::try_from(number).ok()?)));
            Some((p, id.and_then(|id| self.function(id)), p.bounds?))
        }).collect();
        let Some(whole) = objects.iter().map(|o| o.2).reduce(e3d::joined) else {
            self.report.find(LossKind::Missing, "layout space without parts", &space.name);
            return;
        };
        let plate = objects.iter().position(|o| o.1.is_some_and(|f| PLATE.iter().any(|n| f.definition_name.to_lowercase().contains(n))));
        let flat = plate.map_or(whole, |i| objects[i].2);
        let thick = |i: usize| flat.1[i] - flat.0[i];
        let normal = (1..3).fold(0, |a, b| if thick(b) < thick(a) { b } else { a });
        let low = plate.is_some() && self.front_is_low(space, &objects, &flat, normal);
        let view = View::new(normal, low);
        let surface = if plate.is_some() && !low { flat.1[normal] } else { flat.0[normal] };

        // The cabinets at the place of the space: what they are made of is the enclosure, nothing in it.
        let cabinets: Vec<&Function> = m.functions.iter().filter(|f| f.class == CABINET && !space.location.is_empty() && bare(f.properties.get(1240)) == space.location).collect();
        let tags: BTreeSet<&str> = cabinets.iter().map(|f| device(f)).filter(|t| !t.is_empty()).collect();
        if tags.len() > 1 {
            self.report.find(LossKind::Note, "layout space with several cabinets, taken as one enclosure", &space.name);
        }
        let (plinth, bottom) = self.plinth(space, &objects, view.up, whole.0[view.up]);
        let place = if space.location.is_empty() { space.name.clone() } else { format!("+{}", space.location) };
        let taken = |name: &str| self.out.enclosures.iter().any(|e| e.name == name);
        let name = if taken(&place) { (2..).map(|i| format!("{place} {i}")).find(|n| !taken(n)).unwrap_or_default() } else { place };
        let cabinet = cabinets.last();
        let mut out = Enclosure {
            name,
            width: r2(whole.1[view.across] - whole.0[view.across]),
            height: r2(whole.1[view.up] - bottom),
            depth: r2(whole.1[normal] - whole.0[normal]),
            part: cabinet.and_then(|f| f.parts.first()).map(|p| p.number.clone()).unwrap_or_default(),
            tag: cabinet.map(|f| device(f).to_string()).unwrap_or_default(),
            ..Default::default()
        };
        out.source.insert("eplan.space".into(), space.name.as_str().into());
        if plinth > 0.0 {
            out.source.insert("plinth".into(), r2(plinth).into());
        }
        if plate.is_none() {
            self.report.find(LossKind::Missing, "mounting plate of a layout space", &space.name);
        }
        let mut of_cabinet: Vec<Value> = Vec::new();
        for (i, o) in objects.iter().enumerate() {
            let (part, Some(f), around) = o else { continue };
            let size = view.size(around);
            let is_plate = plate == Some(i);
            let kind = match f.class {
                _ if is_plate => "MountingPlate",
                DUCT => "Duct",
                BUSBAR => "Busbar",
                RAIL => "Rail",
                ITEM if f.definition[0] == PLACED => "Device",
                ITEM => "Accessory",
                _ => continue,
            };
            if !is_plate && f.class == ITEM && (plinth > 0.0 && is_plinth(o) || OF_CABINET.contains(&f.definition[0]) && tags.contains(device(f))) {
                of_cabinet.push(json!({ "function": f.row, "tag": f.tag, "kind": f.definition_name, "part": f.parts.first().map_or("", |p| &p.number), "size": size.map(r2) }));
                continue;
            }
            let turns = view.turns(part);
            let number = f.parts.first().map(|p| p.number.clone()).unwrap_or_default();
            if let Some(mesh) = part.mesh.map(|n| &model.meshes[n]).filter(|_| !number.is_empty()) {
                self.model(&number, mesh, part, view, turns, models);
            }
            out.parts.push(Mounted {
                kind: kind.into(),
                at: (r2(if view.right { around.0[view.across] - whole.0[view.across] } else { whole.1[view.across] - around.1[view.across] }), r2(whole.1[view.up] - around.1[view.up])),
                width: r2(size[0]),
                height: r2(size[1]),
                depth: r2(size[2]),
                z: r2(if low { surface - around.1[normal] } else { around.0[normal] - surface }),
                rotation: turns as u16 * 90,
                tag: match kind {
                    "Device" | "Accessory" => device(f).to_string(),
                    "Busbar" => f.tag.clone(),
                    _ => String::new(),
                },
                terminal: if kind == "Device" && f.tag.contains(':') { f.terminal.clone() } else { String::new() },
                part: number,
                source: [("eplan.function".to_string(), json!(f.row))].into(),
                ..Default::default()
            });
        }
        if !of_cabinet.is_empty() {
            self.report.find_some(LossKind::Note, "part of a cabinet, not placed in it", of_cabinet.len(), &out.name);
            self.out.raw.insert(format!("eplan:cabinet:{}", out.name), of_cabinet.into());
        }
        self.out.enclosures.push(out);
    }

    /// Rails and ducts lie on the front of the plate; where they do not say it, where nearly all is.
    fn front_is_low(&mut self, space: &Space, objects: &[Object], plate: &Box3, normal: usize) -> bool {
        let sides = |classes: &[u32]| {
            let at = |o: &Object| (o.2.0[normal] + o.2.1[normal]) / 2.0;
            let on: Vec<f64> = objects.iter().filter(|o| is(o, classes)).map(at).collect();
            (on.iter().filter(|c| **c < plate.0[normal]).count(), on.iter().filter(|c| **c > plate.1[normal]).count())
        };
        let (below, above) = match sides(&[DUCT, RAIL]) {
            (0, 0) => sides(&[DUCT, BUSBAR, RAIL, ITEM]),
            (b, a) if b > 0 && a > 0 => sides(&[DUCT, BUSBAR, RAIL, ITEM]),
            one => one,
        };
        let low = below > 0 && below * 10 >= (below + above) * 9;
        if !low && below > 0 && above > 0 && above * 10 < (below + above) * 9 {
            self.report.find(LossKind::Note, "layout space with parts on both sides of the mounting plate", &space.name);
        }
        low
    }

    /// The height of the plinth and where the cabinet on it begins. (The plinth is under the cabinet, not in it.)
    fn plinth(&mut self, space: &Space, objects: &[Object], up: usize, least: f64) -> (f64, f64) {
        let plinth: Vec<&Object> = objects.iter().filter(|o| is_plinth(o)).collect();
        let bottom = objects.iter().filter(|o| !is_plinth(o)).map(|o| o.2.0[up]).reduce(f64::min);
        let (Some(bottom), false) = (bottom, plinth.is_empty()) else { return (0.0, least) };
        if plinth.iter().any(|o| o.2.1[up] > bottom + INTO_BOTTOM || o.2.0[up] >= bottom) {
            self.report.find(LossKind::Note, "plinth that is not under its cabinet", &space.name);
            return (0.0, least);
        }
        (bottom - plinth.iter().map(|o| o.2.0[up]).fold(bottom, f64::min), bottom)
    }

    fn model(&mut self, number: &str, mesh: &Mesh, part: &Part, view: View, turns: usize, models: &mut Models) {
        match model(mesh, part, view, turns) {
            Err(ASKEW) => models.entry(number.to_string()).or_default().askew = true,
            Err(why) => self.report.find(LossKind::Missing, why, number),
            Ok(model) => {
                let shape = shape(&model);
                match models.get_mut(number) {
                    Some(first) => first.several |= first.shape != shape,
                    None => {
                        models.insert(number.to_string(), Shown { model, shape, ..Default::default() });
                    }
                }
            }
        }
    }
}
