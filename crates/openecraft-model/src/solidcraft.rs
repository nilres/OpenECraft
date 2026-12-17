//! SolidCraft designs (`.sc`), the native files of the parametric CAD program
//! SolidCraft: a ZIP container with `container.json`, the design as `document.json`,
//! meshes as `blobs/<sha256>.mesh` and the evaluated model in `cache/`, or the design
//! as JSON text alone. Lengths are millimetres, z up.
//!
//! Written ([`write`]): triangle meshes as mesh bodies, a component per group, each
//! body coloured by its appearance. SolidCraft rebuilds its model when it opens them.
//!
//! Read ([`read`]): the bodies of the evaluated model the container keeps (B-rep or
//! mesh) where the occurrences of their components place them; without that model
//! the mesh bodies of the design. A design of features saved without its model cannot
//! be read: only SolidCraft can evaluate it. The B-rep is tessellated by
//! `openecraft_step::parse_solidcraft`.

use openecraft_i18n::tr;
use serde::Deserialize;
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;

/// Version of the design files written.
const FORMAT: &str = "solidcraft/76";
const CONTAINER: &str = "solidcraft-container/1";
const MESH_MAGIC: &[u8; 8] = b"SCMESH01";
const BREP_MAGIC: &[u8; 6] = b"SCBREP";
/// Nesting deeper than this in a B-rep record or the component tree is refused.
const MAX_DEPTH: usize = 64;

/// A placement: points are row vectors, `[x, y, z, 1] · M`.
pub type Matrix = [[f64; 4]; 4];

/// Corners and the corner indices of each triangle.
pub type Triangles = (Vec<[f64; 3]>, Vec<[u32; 3]>);

/// Knots in u and v and the homogeneous control points, u-major.
pub type SurfacePoles<'a> = (&'a [f64], &'a [f64], Vec<Vec<[f64; 4]>>);

pub const IDENTITY: Matrix = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]];

/// A point moved by a placement.
pub fn transform(m: &Matrix, p: [f64; 3]) -> [f64; 3] {
    let c = |k: usize| p[0] * m[0][k] + p[1] * m[1][k] + p[2] * m[2][k] + m[3][k];
    [c(0), c(1), c(2)]
}

fn multiply(a: &Matrix, b: &Matrix) -> Matrix {
    let mut out = [[0.0; 4]; 4];
    for (i, row) in out.iter_mut().enumerate() {
        for (j, cell) in row.iter_mut().enumerate() {
            *cell = (0..4).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    out
}

/// The bodies of a design.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Design {
    pub bodies: Vec<Body>,
}

/// A body in the coordinates of its component, with every place the component is put.
#[derive(Clone, Debug, PartialEq)]
pub struct Body {
    pub name: String,
    pub shape: Shape,
    pub placements: Vec<Matrix>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Mesh { positions: Vec<[f64; 3]>, triangles: Vec<[u32; 3]> },
    Brep(Box<Brep>),
}

/// The boundary representation of a solid or sheet body as SolidCraft keeps it.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Brep {
    pub vertices: Vec<Vertex>,
    pub edges: Vec<Edge>,
    pub faces: Vec<Face>,
    #[serde(default)]
    pub shells: Vec<Shell>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Vertex {
    pub point: [f64; 3],
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Edge {
    pub curve: Curve,
    /// The curve as a NURBS curve, where it is not a line.
    #[serde(default)]
    pub nurbs: Option<Spline>,
    /// Parameters of the start and end vertex on the curve (and on `nurbs`).
    pub interval: [f64; 2],
    /// Start and end vertex; the same for a closed edge.
    pub vertices: [usize; 2],
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Curve {
    /// `start + t · (end − start)`.
    Line { start: [f64; 3], end: [f64; 3] },
    Circle { frame: Frame, radius: f64 },
    #[serde(other)]
    Other,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Frame {
    pub origin: [f64; 3],
    pub x_axis: [f64; 3],
    pub y_axis: [f64; 3],
}

/// A B-spline curve: control points as (x, y, z, w), multiplied through by the weight.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Spline {
    RationalSpline { knots: Vec<f64>, homogeneous: Vec<[f64; 4]> },
    Spline { knots: Vec<f64>, points: Vec<[f64; 3]> },
    #[serde(other)]
    Other,
}

impl Spline {
    /// Knots (every one repeated by its multiplicity) and homogeneous control points.
    pub fn poles(&self) -> Option<(&[f64], Vec<[f64; 4]>)> {
        match self {
            Spline::RationalSpline { knots, homogeneous } => Some((knots, homogeneous.clone())),
            Spline::Spline { knots, points } => Some((knots, points.iter().map(|p| [p[0], p[1], p[2], 1.0]).collect())),
            Spline::Other => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Face {
    pub surface: Surface,
    /// The surface as a NURBS surface, where it is not a plane.
    #[serde(default)]
    pub nurbs: Option<SplineSurface>,
    /// Boundaries: the coedges of a loop are listed against their order along it.
    pub loops: Vec<Loop>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Surface {
    /// `origin + u · u_axis + v · v_axis`.
    Plane { origin: [f64; 3], u_axis: [f64; 3], v_axis: [f64; 3] },
    #[serde(other)]
    Other,
}

/// A B-spline surface: control points u-major, as (x, y, z, w) multiplied through by
/// the weight.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SplineSurface {
    RationalSpline { u_knots: Vec<f64>, v_knots: Vec<f64>, homogeneous: Vec<Vec<[f64; 4]>> },
    Spline { u_knots: Vec<f64>, v_knots: Vec<f64>, points: Vec<Vec<[f64; 3]>> },
    #[serde(other)]
    Other,
}

impl SplineSurface {
    pub fn poles(&self) -> Option<SurfacePoles<'_>> {
        match self {
            SplineSurface::RationalSpline { u_knots, v_knots, homogeneous } => Some((u_knots, v_knots, homogeneous.clone())),
            SplineSurface::Spline { u_knots, v_knots, points } => Some((u_knots, v_knots, points.iter().map(|row| row.iter().map(|p| [p[0], p[1], p[2], 1.0]).collect()).collect())),
            SplineSurface::Other => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Loop {
    #[serde(default)]
    pub edges: Vec<Coedge>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Coedge {
    pub edge: usize,
    /// The loop runs along the edge (from its start to its end vertex).
    pub forward: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Shell {
    pub faces: Vec<ShellFace>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ShellFace {
    pub face: usize,
    /// Set when the outside of the face is against the normal of its surface.
    pub forward: bool,
}

fn not_design() -> String {
    tr("Not a SolidCraft design (.sc)").to_string()
}

fn damaged() -> String {
    tr("The SolidCraft design is damaged").to_string()
}

/// Reads a design (container or JSON text).
pub fn read(bytes: &[u8]) -> Result<Design, String> {
    let mut files: HashMap<String, Vec<u8>> = HashMap::new();
    let document = if bytes.starts_with(b"PK\x03\x04") {
        files = crate::zip::read_zip(bytes).map_err(|_| not_design())?.into_iter().collect();
        let container: Value = files.get("container.json").and_then(|c| serde_json::from_slice(c).ok()).ok_or_else(not_design)?;
        if !container["format"].as_str().is_some_and(|f| f.starts_with("solidcraft-container/")) {
            return Err(not_design());
        }
        files.remove("document.json").ok_or_else(not_design)?
    } else {
        bytes.to_vec()
    };
    let document: Value = serde_json::from_slice(&document).map_err(|_| not_design())?;
    if !document["format"].as_str().is_some_and(|f| f.starts_with("solidcraft/")) {
        return Err(not_design());
    }
    let places = Places::new(&document);
    if let Some(bodies) = cached_bodies(&files, &places) {
        return Ok(Design { bodies });
    }
    document_meshes(&document, &files, &places).map(|bodies| Design { bodies })
}

/// Where the components are put: the occurrences of each component.
struct Places {
    /// Component, the component it is placed in, placement.
    occurrences: Vec<(u64, u64, Matrix)>,
    known: std::cell::RefCell<HashMap<u64, Vec<Matrix>>>,
}

impl Places {
    fn new(document: &Value) -> Places {
        let occurrences = document["occurrences"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|o| !o["suppressed"].as_bool().unwrap_or(false))
            .filter_map(|o| {
                let matrix: Matrix = serde_json::from_value(o["transform"].clone()).unwrap_or(IDENTITY);
                Some((o["component"].as_u64()?, o["parent"].as_u64().unwrap_or(0), matrix))
            })
            .collect();
        Places { occurrences, known: Default::default() }
    }

    /// Every placement of a component in the design (the root component: once, as it is).
    fn of(&self, component: u64) -> Vec<Matrix> {
        self.within(component, 0)
    }

    fn within(&self, component: u64, depth: usize) -> Vec<Matrix> {
        if component == 0 || depth > MAX_DEPTH {
            return vec![IDENTITY];
        }
        if let Some(known) = self.known.borrow().get(&component) {
            return known.clone();
        }
        let mut out = Vec::new();
        for (c, parent, matrix) in &self.occurrences {
            if *c == component && *parent != component {
                out.extend(self.within(*parent, depth + 1).iter().map(|p| multiply(matrix, p)));
            }
        }
        // A component that is not placed is shown where it was modelled.
        if out.is_empty() {
            out.push(IDENTITY);
        }
        self.known.borrow_mut().insert(component, out.clone());
        out
    }
}

/// The bodies of the evaluated model kept in `cache/` (its last state); none if the
/// container has no readable model.
fn cached_bodies(files: &HashMap<String, Vec<u8>>, places: &Places) -> Option<Vec<Body>> {
    let model: Value = serde_json::from_slice(files.get("cache/model.json")?).ok()?;
    let data = files.get("cache/bodies.bin")?;
    if !model["format"].as_str()?.starts_with("solidcraft-model-cache/") {
        return None;
    }
    let slices: Vec<[usize; 2]> = serde_json::from_value(model["slices"].clone()).ok()?;
    let groups: Vec<Vec<usize>> = serde_json::from_value(model["bodies"].clone()).ok()?;
    let m = &model["model"];
    let model_bodies = m["model_bodies"].as_array()?;
    let state = m["states"].as_array()?.last()?;
    let ranges: Vec<[usize; 2]> = serde_json::from_value(state["bodies"].clone()).ok()?;
    let mut bodies = Vec::new();
    for [start, count] in ranges {
        for mb in model_bodies.get(start..start.checked_add(count)?)? {
            let name = mb["name"].as_str().unwrap_or_default().to_string();
            let placements = places.of(mb["component"].as_u64().unwrap_or(0));
            for &slice in groups.get(mb["body"].as_u64()? as usize)? {
                let [offset, len] = *slices.get(slice)?;
                let shape = shape(data.get(offset..offset.checked_add(len)?)?).ok()?;
                bodies.push(Body { name: name.clone(), shape, placements: placements.clone() });
            }
        }
    }
    Some(bodies)
}

/// A body of the model cache: a B-rep record or a mesh.
fn shape(bytes: &[u8]) -> Result<Shape, String> {
    if bytes.starts_with(MESH_MAGIC) {
        let (positions, triangles) = mesh(bytes)?;
        return Ok(Shape::Mesh { positions, triangles });
    }
    if !bytes.starts_with(BREP_MAGIC) || bytes.len() < 8 {
        return Err(damaged());
    }
    let mut reader = Reader { bytes, at: 8 };
    let record = reader.value(0)?;
    let brep: Brep = serde_json::from_value(record["solid"].clone()).map_err(|e| format!("{}: {e}", damaged()))?;
    Ok(Shape::Brep(Box::new(brep)))
}

/// The mesh bodies of the design's mesh features, for a design without its model.
fn document_meshes(document: &Value, files: &HashMap<String, Vec<u8>>, places: &Places) -> Result<Vec<Body>, String> {
    let mut bodies = Vec::new();
    for feature in document["features"].as_array().into_iter().flatten() {
        if feature["suppressed"].as_bool().unwrap_or(false) {
            continue;
        }
        if feature["type"] != "mesh_import" {
            if feature["body_names"].as_array().is_some_and(|b| !b.is_empty()) {
                return Err(tr("The SolidCraft design was saved without its model: save it in SolidCraft with the model cache").to_string());
            }
            continue;
        }
        let placements = places.of(feature["component"].as_u64().unwrap_or(0));
        for m in feature["meshes"].as_array().into_iter().flatten() {
            let (positions, triangles) = match m["mesh_blob"].as_str() {
                Some(blob) => mesh(files.get(blob).ok_or_else(damaged)?)?,
                None => {
                    let flat: Vec<f64> = serde_json::from_value(m["positions"].clone()).map_err(|_| damaged())?;
                    let index: Vec<u32> = serde_json::from_value(m["triangles"].clone()).map_err(|_| damaged())?;
                    (flat.as_chunks::<3>().0.to_vec(), index.as_chunks::<3>().0.to_vec())
                }
            };
            if triangles.iter().flatten().any(|&i| i as usize >= positions.len()) {
                return Err(damaged());
            }
            bodies.push(Body { name: m["name"].as_str().unwrap_or_default().to_string(), shape: Shape::Mesh { positions, triangles }, placements: placements.clone() });
        }
    }
    if bodies.is_empty() {
        return Err(tr("The SolidCraft design has no bodies").to_string());
    }
    Ok(bodies)
}

/// A mesh file: `SCMESH01`, then either the number of coordinates and of indices
/// (u64 each, a blob of the design) or a JSON header with the number of positions and
/// triangles (u32 length first, a body of the model cache); then the coordinates
/// (f64) and the indices (u32), little endian.
fn mesh(bytes: &[u8]) -> Result<Triangles, String> {
    if !bytes.starts_with(MESH_MAGIC) || bytes.len() < 16 {
        return Err(damaged());
    }
    let u64_at = |i: usize| bytes.get(i..i + 8).map(|b| u64::from_le_bytes(b.try_into().unwrap_or_default()) as usize);
    let (coordinates, indices, start) = if bytes[12] == b'{' {
        let len = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize;
        let header: Value = bytes.get(12..12 + len).and_then(|h| serde_json::from_slice(h).ok()).ok_or_else(damaged)?;
        let count = |key: &str| header[key].as_u64().map(|n| n as usize * 3).ok_or_else(damaged);
        (count("positions")?, count("triangles")?, 12 + len)
    } else {
        (u64_at(8).ok_or_else(damaged)?, u64_at(16).ok_or_else(damaged)?, 24)
    };
    let end = coordinates.checked_mul(8).and_then(|c| indices.checked_mul(4).and_then(|i| c.checked_add(i))).and_then(|n| n.checked_add(start)).ok_or_else(damaged)?;
    if end > bytes.len() || coordinates % 3 != 0 || indices % 3 != 0 {
        return Err(damaged());
    }
    let f = |k: usize| f64::from_le_bytes(bytes[start + 8 * k..start + 8 * k + 8].try_into().unwrap_or_default());
    let positions: Vec<[f64; 3]> = (0..coordinates / 3).map(|k| [f(3 * k), f(3 * k + 1), f(3 * k + 2)]).collect();
    let base = start + 8 * coordinates;
    let i = |k: usize| u32::from_le_bytes(bytes[base + 4 * k..base + 4 * k + 4].try_into().unwrap_or_default());
    let triangles: Vec<[u32; 3]> = (0..indices / 3).map(|k| [i(3 * k), i(3 * k + 1), i(3 * k + 2)]).collect();
    if triangles.iter().flatten().any(|&t| t as usize >= positions.len()) || positions.iter().flatten().any(|c| !c.is_finite()) {
        return Err(damaged());
    }
    Ok((positions, triangles))
}

/// Reader of the tagged binary values of a B-rep record: null, true, false, i64,
/// u64, f64, string, list and map; lengths and counts are u32, numbers little endian.
struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8], String> {
        let b = self.bytes.get(self.at..self.at.checked_add(n).ok_or_else(damaged)?).ok_or_else(damaged)?;
        self.at += n;
        Ok(b)
    }

    fn u32(&mut self) -> Result<usize, String> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
    }

    fn eight(&mut self) -> Result<[u8; 8], String> {
        self.take(8)?.try_into().map_err(|_| damaged())
    }

    fn string(&mut self) -> Result<String, String> {
        let n = self.u32()?;
        Ok(String::from_utf8_lossy(self.take(n)?).into_owned())
    }

    fn value(&mut self, depth: usize) -> Result<Value, String> {
        if depth > MAX_DEPTH {
            return Err(damaged());
        }
        let tag = self.take(1)?[0];
        Ok(match tag {
            0 => Value::Null,
            1 => Value::Bool(true),
            2 => Value::Bool(false),
            3 => Value::from(i64::from_le_bytes(self.eight()?)),
            4 => Value::from(u64::from_le_bytes(self.eight()?)),
            5 => serde_json::Number::from_f64(f64::from_le_bytes(self.eight()?)).map_or(Value::Null, Value::Number),
            6 => Value::String(self.string()?),
            7 => {
                let n = self.u32()?;
                // Every value takes at least one byte.
                if n > self.bytes.len() - self.at {
                    return Err(damaged());
                }
                Value::Array((0..n).map(|_| self.value(depth + 1)).collect::<Result<_, _>>()?)
            }
            8 => {
                let n = self.u32()?;
                if n > self.bytes.len() - self.at {
                    return Err(damaged());
                }
                let mut map = Map::new();
                for _ in 0..n {
                    let key = self.string()?;
                    map.insert(key, self.value(depth + 1)?);
                }
                Value::Object(map)
            }
            _ => return Err(damaged()),
        })
    }
}

/// A group of meshes to write: a component of the design.
pub struct Group<'a> {
    pub name: &'a str,
    pub bodies: Vec<MeshBody<'a>>,
}

/// A mesh body: triangles in mm, z up.
pub struct MeshBody<'a> {
    pub name: &'a str,
    pub color: [u8; 3],
    pub transparent: bool,
    pub triangles: &'a [[[f32; 3]; 3]],
}

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// A mesh blob of the design with its corners merged.
fn mesh_blob(triangles: &[[[f32; 3]; 3]]) -> Vec<u8> {
    let mut index: HashMap<[u32; 3], u32> = HashMap::new();
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    for t in triangles {
        for p in t {
            let next = positions.len() as u32;
            let i = *index.entry(p.map(f32::to_bits)).or_insert_with(|| {
                positions.push(*p);
                next
            });
            indices.push(i);
        }
    }
    let mut out = MESH_MAGIC.to_vec();
    out.extend((positions.len() as u64 * 3).to_le_bytes());
    out.extend((indices.len() as u64).to_le_bytes());
    for c in positions.iter().flatten() {
        out.extend((*c as f64).to_le_bytes());
    }
    for i in indices {
        out.extend(i.to_le_bytes());
    }
    out
}

/// A design (container) with a component per group holding its meshes as mesh
/// bodies; the bodies keep their colour as appearance, see-through ones half opaque.
pub fn write(title: &str, groups: &[Group]) -> Vec<u8> {
    let mut zip = crate::zip::ZipWriter::new("1980-01-01");
    let mut next_id = 1u64;
    let mut id = || {
        next_id += 1;
        next_id - 1
    };
    let (mut features, mut components, mut occurrences) = (Vec::new(), Vec::new(), Vec::new());
    let mut appearances = Map::new();
    let mut taken: Vec<String> = Vec::new();
    let mut unique = |name: &str, fallback: &str| {
        let base = if name.trim().is_empty() { fallback.to_string() } else { name.trim().to_string() };
        let mut name = base.clone();
        let mut n = 1;
        while taken.contains(&name) {
            n += 1;
            name = format!("{base} ({n})");
        }
        taken.push(name.clone());
        name
    };
    for (k, group) in groups.iter().enumerate() {
        let group_name = unique(group.name, "Group");
        let (component, occurrence) = (id(), id());
        let mut meshes = Vec::new();
        let mut names = Vec::new();
        for body in group.bodies.iter().filter(|b| !b.triangles.is_empty()) {
            let name = unique(body.name, "Body");
            let blob = mesh_blob(body.triangles);
            let path = format!("blobs/{}.mesh", sha256(&blob));
            zip.add(&path, &blob);
            meshes.push(json!({ "name": name, "positions": [], "triangles": [], "mesh_blob": path }));
            appearances.insert(name.clone(), json!({ "name": "Custom", "color": body.color, "opacity": if body.transparent { 0.4 } else { 1.0 } }));
            names.push(name);
        }
        components.push(json!({ "id": component, "identification_color_index": k, "name": group_name, "parent": 0 }));
        occurrences.push(json!({ "id": occurrence, "component": component, "parent": 0, "name": format!("{group_name}:1"), "transform": IDENTITY, "grounded": true }));
        if !meshes.is_empty() {
            features.push(json!({
                "id": id(), "name": group_name, "suppressed": false, "body_names": names, "component": component,
                "inserted": true, "type": "mesh_import", "file": format!("{group_name}.stl"), "meshes": meshes,
            }));
        }
    }
    let document = json!({
        "format": FORMAT,
        "name": title,
        "units": "mm",
        "params": [],
        "features": features,
        "next_id": id(),
        "reserved_body_names": [],
        "components": components,
        "next_component_color_index": groups.len(),
        "occurrences": occurrences,
        "appearances": { "bodies": appearances },
    });
    zip.add("document.json", document.to_string().as_bytes());
    zip.add("container.json", json!({ "format": CONTAINER }).to_string().as_bytes());
    zip.finish()
}

#[cfg(test)]
mod tests;
