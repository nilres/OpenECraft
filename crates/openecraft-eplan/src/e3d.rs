//! The 3D file of a layout space (`.e3d`, versions 1 to 4): meshes and the parts that place them, in millimetres.
//!
//! The structure is described by [ecad-view](https://github.com/Canary-ECAD/ecad-view) (`docs/formats.md`, MIT).
//! Little endian: the view the model was stored in, its lights and textures, the meshes, then the parts. Each part has
//! the number of the object it shows. Colours, edges, textures and texts are passed over.

use openecraft_i18n::{tr, tr_fmt};

#[cfg(test)]
mod tests;
#[cfg(test)]
pub(crate) use tests::{boxes};

type V3 = [f64; 3];

/// A rotation and a translation: `p' = [r|t] p`.
pub type Place = [[f64; 4]; 3];

/// Corners and the triangles between them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    pub corners: Vec<V3>,
    pub triangles: Vec<[u32; 3]>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Part {
    /// Class and number of its object, from version 3 on.
    pub object: Option<(i16, i32)>,
    pub mesh: Option<usize>,
    pub place: Place,
    /// The box around its faces: exact where it is turned by multiples of 90°.
    pub bounds: Option<(V3, V3)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Model {
    pub meshes: Vec<Mesh>,
    pub parts: Vec<Part>,
}

/// `v` turned as `place` says.
pub fn turned(place: &Place, v: V3) -> V3 {
    place.map(|r| r[0] * v[0] + r[1] * v[1] + r[2] * v[2])
}

/// The smallest box around `points`.
pub fn bounds(points: impl IntoIterator<Item = V3>) -> Option<(V3, V3)> {
    points.into_iter().map(|p| (p, p)).reduce(joined)
}

/// The smallest box around two.
pub fn joined(a: (V3, V3), b: (V3, V3)) -> (V3, V3) {
    (std::array::from_fn(|i| a.0[i].min(b.0[i])), std::array::from_fn(|i| a.1[i].max(b.1[i])))
}

struct Bytes<'a>(&'a [u8]);

impl<'a> Bytes<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let (taken, rest) = self.0.split_at_checked(n).ok_or(tr("the file ends too early"))?;
        self.0 = rest;
        Ok(taken)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], String> {
        self.take(N)?.try_into().map_err(|_| tr("the file ends too early").into())
    }

    fn byte(&mut self) -> Result<u8, String> {
        Ok(self.array::<1>()?[0])
    }

    fn short(&mut self) -> Result<i16, String> {
        self.array().map(i16::from_le_bytes)
    }

    fn long(&mut self) -> Result<i32, String> {
        self.array().map(i32::from_le_bytes)
    }

    fn float(&mut self) -> Result<f64, String> {
        self.array().map(f32::from_le_bytes).map(f64::from)
    }

    fn vector(&mut self) -> Result<V3, String> {
        Ok([self.float()?, self.float()?, self.float()?])
    }

    /// The columns of the rotation and the translation.
    fn place(&mut self) -> Result<Place, String> {
        let c = [self.vector()?, self.vector()?, self.vector()?, self.vector()?];
        Ok(std::array::from_fn(|i| c.map(|v| v[i])))
    }

    /// How many of something follow, each of at least a byte.
    fn count(&mut self) -> Result<usize, String> {
        usize::try_from(self.long()?).ok().filter(|&n| n <= self.0.len()).ok_or_else(|| tr("a count that cannot be").into())
    }
}

fn triangles(mode: u8, corners: &[u32]) -> Vec<[u32; 3]> {
    match mode {
        4 => corners.windows(3).enumerate().map(|(i, c)| if i % 2 == 0 { [c[0], c[1], c[2]] } else { [c[1], c[0], c[2]] }).collect(),
        5 => corners.get(1..).unwrap_or_default().windows(2).map(|c| [corners[0], c[0], c[1]]).collect(),
        6 => corners.as_chunks().0.to_vec(),
        // Points and lines.
        _ => Vec::new(),
    }
}

/// The mode of a run of elements and the corners it names.
fn elements(b: &mut Bytes, version: u8) -> Result<(u8, Vec<u32>), String> {
    if version >= 2 {
        b.vector()?;
    }
    let mode = b.byte()?;
    b.long()?;
    let wide = b.byte()?;
    let n = b.count()?;
    let raw = b.take(n)?;
    let corners = match wide {
        0 => raw.iter().map(|&c| c.into()).collect(),
        1 => raw.as_chunks().0.iter().map(|&c| u16::from_le_bytes(c).into()).collect(),
        _ => return Err(tr("elements of a kind that is not known").into()),
    };
    if mode > 6 {
        return Err(tr("elements of a kind that is not known").into());
    }
    Ok((mode, corners))
}

fn mesh(b: &mut Bytes, version: u8) -> Result<Mesh, String> {
    let has = b.byte()?;
    let size = [(1, 3), (2, 3), (4, 2)].iter().filter(|(bit, _)| has & bit != 0).map(|x| x.1).sum::<usize>();
    let n = b.count()?;
    let values: Vec<f64> = b.take(n)?.as_chunks().0.iter().map(|&v| f32::from_le_bytes(v).into()).collect();
    let mut out = Mesh::default();
    if has & 1 != 0 {
        out.corners = values.chunks_exact(size).map(|c| [c[0], c[1], c[2]]).collect();
    }
    for _ in 0..b.count()? {
        b.take(1 + 4 + 2)?;
        let (mode, corners) = elements(b, version)?;
        if has & 1 != 0 {
            if corners.iter().any(|&c| c as usize >= out.corners.len()) {
                return Err(tr("a face with a corner that is not there").into());
            }
            out.triangles.extend(triangles(mode, &corners));
        }
    }
    for _ in 0..b.count()? {
        b.take(4 + 4 + 1)?;
        elements(b, version)?;
    }
    Ok(out)
}

fn part(b: &mut Bytes, version: u8, meshes: &[Option<(V3, V3)>]) -> Result<Part, String> {
    let number = b.short()?;
    let place = b.place()?;
    b.take(4)?;
    let object = if version >= 3 { Some((b.short()?, b.long()?)) } else { None };
    if version >= 4 {
        for _ in 0..b.count()? {
            b.place()?;
            b.take(4 + 2)?;
            let n = b.count()?;
            b.take(n)?;
        }
    }
    let mesh = usize::try_from(number).ok().filter(|&n| n < meshes.len());
    let around = mesh.and_then(|n| meshes[n]).and_then(|(lo, hi)| {
        bounds((0..8).map(|k| {
            let v = turned(&place, std::array::from_fn(|i| if k >> i & 1 == 0 { lo[i] } else { hi[i] }));
            std::array::from_fn(|i| v[i] + place[i][3])
        }))
    });
    Ok(Part { object, mesh, place, bounds: around })
}

pub fn read(bytes: &[u8]) -> Result<Model, String> {
    let mut b = Bytes(bytes);
    let version = b.byte()?;
    if !(1..=4).contains(&version) {
        return Err(tr_fmt!("version {} is not known", version));
    }
    // How the view was turned when it was stored: the parts are placed without it. Then its box and two colours.
    b.place()?;
    b.take(12 + 4 + 4)?;
    for _ in 0..b.count()? {
        let kind = b.byte()?;
        b.take(4 + match kind {
            1 | 2 => 12,
            3 => 12 + 12 + 8,
            _ => 0,
        })?;
    }
    for _ in 0..b.count()? {
        b.byte()?;
        let (w, h) = (b.short()?, b.short()?);
        let pixels = usize::try_from(w).ok().zip(usize::try_from(h).ok()).ok_or(tr("a texture without a size"))?;
        b.take(pixels.0 * pixels.1 * 4)?;
    }
    let meshes = (0..b.count()?).map(|_| mesh(&mut b, version)).collect::<Result<Vec<_>, _>>()?;
    let around: Vec<_> = meshes.iter().map(|m| bounds(m.triangles.iter().flatten().map(|&c| m.corners[c as usize]))).collect();
    let parts = (0..b.count()?).map(|_| part(&mut b, version, &around)).collect::<Result<Vec<_>, _>>()?;
    if !b.0.is_empty() {
        return Err(tr("more data than expected").into());
    }
    Ok(Model { meshes, parts })
}
