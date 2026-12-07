//! Reference drawings (xrefs): the DXF / DWG drawing of another trade under a page or a
//! level, linked to its file and kept as an embedded copy (see `crate::ref_drawing`).

use super::document::Document;
use crate::geom::{p, P};
use serde::{Deserialize, Serialize};

/// A drawing of another trade under a page or a level. Its elements are not items of
/// the page: they are drawn under it and cannot be edited, only shown, hidden and
/// read again from the file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RefDrawing {
    pub id: u64,
    pub name: String,
    /// The linked file: relative to the project's folder (`/` between folders) or
    /// absolute.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub path: String,
    /// The embedded copy: the drawing as DXF in a ZIP archive, so that the project
    /// shows it without the file.
    pub file: Document,
    /// Where the drawing's origin lies: on a page in millimetres of the page, under a
    /// level in the building's floor plan (x, z) in millimetres.
    pub at: P,
    /// Scale 1 : `scale`: millimetres of the drawing per millimetre of the page (1
    /// under a level).
    pub scale: f32,
    /// Turn about the origin, degrees counter-clockwise.
    #[serde(skip_serializing_if = "is_zero")]
    pub angle: f32,
    /// The drawing's layers and whether they are shown and printed.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub layers: Vec<RefLayer>,
    /// How faint it is drawn, per cent towards the paper (0: in its own colours).
    pub fade: u8,
    /// The linked file when it was read: its modification time (seconds since 1970,
    /// 0: unknown) and its size in bytes.
    #[serde(skip_serializing_if = "is_zero_u64")]
    pub modified: u64,
    #[serde(skip_serializing_if = "is_zero_u64")]
    pub size: u64,
}

impl Default for RefDrawing {
    fn default() -> Self {
        RefDrawing {
            id: 0,
            name: String::new(),
            path: String::new(),
            file: Document::default(),
            at: P::default(),
            scale: 1.0,
            angle: 0.0,
            layers: Vec::new(),
            fade: 50,
            modified: 0,
            size: 0,
        }
    }
}

/// A layer of a reference drawing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RefLayer {
    pub name: String,
    pub visible: bool,
    pub print: bool,
    /// Its colour in the drawing; none: black.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<[u8; 3]>,
}

impl Default for RefLayer {
    fn default() -> Self {
        RefLayer { name: String::new(), visible: true, print: true, color: None }
    }
}

fn is_zero(v: &f32) -> bool {
    *v == 0.0
}

fn is_zero_u64(v: &u64) -> bool {
    *v == 0
}

impl RefDrawing {
    /// The scale, never zero or negative.
    pub fn factor(&self) -> f32 {
        if self.scale > 0.0 { self.scale } else { 1.0 }
    }

    /// Where the point `q` of the drawing (mm, y up) lies on the page (mm, y down) or
    /// in the floor plan of the level.
    pub fn place(&self, q: P) -> P {
        let (sin, cos) = self.angle.to_radians().sin_cos();
        let k = self.factor();
        p(self.at.x + (q.x * cos - q.y * sin) / k, self.at.y - (q.x * sin + q.y * cos) / k)
    }

    /// The point of the drawing under the point `q` of the page or the level.
    pub fn unplace(&self, q: P) -> P {
        let (sin, cos) = self.angle.to_radians().sin_cos();
        let k = self.factor();
        let (x, y) = ((q.x - self.at.x) * k, (self.at.y - q.y) * k);
        p(x * cos + y * sin, -x * sin + y * cos)
    }

    /// The state of the layer `name` (any case), if the drawing has it.
    pub fn layer(&self, name: &str) -> Option<&RefLayer> {
        self.layers.iter().find(|l| l.name.eq_ignore_ascii_case(name))
    }
}
