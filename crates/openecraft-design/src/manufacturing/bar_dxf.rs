//! The flat pattern of a copper bar as DXF at 1:1, for the workshop that cuts, punches and bends it.

use super::bars::{CopperBar, CopperBarExt};
use super::{nc_files, num};
use crate::geom::p;
use crate::panel::copper::inherited::{inherited_drilling, Inherited, Neighbours};
use crate::model::manufacturing::NcLayer;
use crate::model::Project;
use crate::production::nc_dxf::{circle, file_name_of, layer_name, polyline, Layers};
use openecraft_i18n::{tr, tr_fmt};
use std::fmt::Write;

/// Layer of the bend lines and their texts: nothing on it is cut.
const BEND: &str = "BEND";

/// A bar developed flat as DXF, its outline, holes and slots on the layers of the NC data of the sheets
/// ([`NcDxf`](crate::production::nc_dxf::NcDxf), `{face}` is `BAR`): a slot is a cutout, and so is a hole over the limit
/// diameter. A bend line lies in the middle of its bending zone on the layer `BEND`, with the number, the angle (without
/// springback) and the inner radius of the bend; `EDGE`: edgewise. Millimetres, origin at the lower edge of the start of
/// the bar. The texts are the same in every language. The holes the bar takes over are made like its own.
pub fn dxf(prj: &Project, b: &CopperBar) -> Result<String, String> {
    dxf_with(prj, b, &inherited_drilling(prj, b))
}

fn dxf_with(prj: &Project, b: &CopperBar, inherited: &Inherited) -> Result<String, String> {
    if b.bends.len() + 1 != b.segments.len() {
        // `flat` leaves out what has no counterpart: the length would be wrong.
        return Err(tr_fmt!("Copper bar {}: {} segments need {} bends", b.name, b.segments.len(), b.segments.len().saturating_sub(1)));
    }
    let m = &prj.layout.manufacturing;
    let (f, s) = (b.flat_with(&m.bar_rules, inherited), &m.nc_dxf);
    let name = |l: &NcLayer, d: f32| layer_name(&l.name, "bar", d, "");
    let outline = name(&s.outline, 0.0);
    let mut layers = Layers::default();
    layers.add(outline.clone(), s.outline.color);
    layers.add(BEND.into(), 3);
    let mut out = String::new();
    let (length, width) = (f.length, b.width);
    polyline(&mut out, &outline, &[p(0.0, 0.0), p(length, 0.0), p(length, width), p(0.0, width)].map(|q| (q, 0.0)));
    for h in &f.holes {
        let (c, r) = (p(h.at, width / 2.0 + h.across), h.diameter / 2.0);
        let slot = h.slot > h.diameter;
        let large = s.limit_diameter > 0.0 && h.diameter > s.limit_diameter;
        let kind = if slot || large { &s.cutouts } else { &s.holes };
        let layer = name(kind, h.diameter);
        layers.add(layer.clone(), kind.color);
        if slot {
            let half = h.slot / 2.0 - r;
            let (x0, x1, y0, y1) = (c.x - half, c.x + half, c.y - r, c.y + r);
            polyline(&mut out, &layer, &[(p(x0, y0), 0.0), (p(x1, y0), 1.0), (p(x1, y1), 0.0), (p(x0, y1), 1.0)]);
        } else {
            circle(&mut out, &layer, c, r);
        }
    }
    for fb in &f.bends {
        let (x, n, angle, radius) = (fb.at, fb.index + 1, num(fb.angle), num(fb.radius));
        let edge = if fb.edgewise { " EDGE" } else { "" };
        let _ = write!(out, "0\nLINE\n8\n{BEND}\n6\nDASHED\n10\n{x:.3}\n20\n0.0\n30\n0.0\n11\n{x:.3}\n21\n{width:.3}\n31\n0.0\n");
        let _ = write!(out, "0\nTEXT\n8\n{BEND}\n10\n{x:.3}\n20\n{:.3}\n30\n0.0\n40\n3.0\n1\nB{n} {angle}%%d R{radius}{edge}\n", width + 2.0);
    }
    Ok(layers.file(&out))
}

/// The bar of a name or an id; without one the only bar of the project.
pub fn find<'a>(prj: &'a Project, bar: Option<&str>) -> Result<&'a CopperBar, String> {
    let bars = &prj.layout.manufacturing.bars;
    let Some(n) = bar else {
        return match bars.as_slice() {
            [] => Err(tr("The project has no copper bars").to_string()),
            [one] => Ok(one),
            _ => Err(tr("The project has several copper bars: name one").to_string()),
        };
    };
    // The name first: a bar can be named like the id of another.
    let mut named = bars.iter().filter(|b| b.name == n);
    match (named.next(), named.next()) {
        (Some(b), None) => Ok(b),
        (None, _) => bars.iter().find(|b| b.id.to_string() == n).ok_or_else(|| tr_fmt!("No copper bar {}", n)),
        _ => Err(tr_fmt!("Several copper bars are named {}: use the id", n)),
    }
}

/// The DXF files of all bars, or of those of one enclosure, in a ZIP file, named as the NC data of the sheets with the
/// name of the bar for `{face}`.
pub fn zip(prj: &Project, enclosure: Option<&str>) -> Result<Vec<u8>, String> {
    let bars = prj.layout.manufacturing.bars.iter().filter(|b| enclosure.is_none_or(|e| e == b.enclosure));
    let near = Neighbours::new(prj, enclosure);
    let files = bars.map(|b| Ok((file_name_of(prj, &b.enclosure, &b.name), dxf_with(prj, b, &near.inherited(b))?.into_bytes()))).collect::<Result<Vec<_>, String>>()?;
    if files.is_empty() {
        return Err(match enclosure {
            Some(e) => tr_fmt!("{} has no copper bars", e),
            None => tr("The project has no copper bars").to_string(),
        });
    }
    Ok(nc_files::pack(files, "dxf"))
}

#[cfg(test)]
mod tests;
