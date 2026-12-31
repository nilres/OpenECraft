//! The flat pattern of a copper bar as DXF, for the shop that cuts, punches and bends it.

use super::bars::{CopperBar, CopperBarExt};
use super::num;
use crate::model::Project;
use crate::zip::ZipWriter;
use openecraft_i18n::{tr, tr_fmt};
use std::fmt::Write;

/// A bar developed flat as DXF: the outline (`OUTLINE`), the holes and slots on a layer per diameter (`HOLE_D9.0`,
/// `SLOT_D11.0`), the bend lines in the middle of their bending zones with number, angle and inner radius (`BEND`);
/// millimetres, origin at the lower edge of the start of the bar. The texts are the same in every language.
pub fn dxf(prj: &Project, b: &CopperBar) -> String {
    let f = b.flat(&prj.layout.manufacturing.bar_rules);
    let layer = |h: &super::bars::FlatHole| format!("{}_D{:.1}", if h.slot > h.diameter { "SLOT" } else { "HOLE" }, h.diameter);
    let mut layers: Vec<(String, u8)> = vec![("OUTLINE".into(), 7), ("BEND".into(), 1)];
    for h in &f.holes {
        if !layers.iter().any(|l| l.0 == layer(h)) {
            layers.push((layer(h), 5));
        }
    }
    let mut out = String::new();
    crate::dxf_header::header(&mut out, &layers);
    out.push_str("0\nSECTION\n2\nENTITIES\n");
    // Corners with the bulge of the edge after them (1: a half circle).
    let poly = |out: &mut String, layer: &str, pts: &[(f32, f32, f32)]| {
        let _ = write!(out, "0\nPOLYLINE\n8\n{layer}\n66\n1\n70\n1\n10\n0.0\n20\n0.0\n30\n0.0\n");
        for (x, y, bulge) in pts {
            let _ = write!(out, "0\nVERTEX\n8\n{layer}\n10\n{x:.3}\n20\n{y:.3}\n30\n0.0\n");
            if *bulge != 0.0 {
                let _ = write!(out, "42\n{bulge:.1}\n");
            }
        }
        let _ = write!(out, "0\nSEQEND\n8\n{layer}\n");
    };
    poly(&mut out, "OUTLINE", &[(0.0, 0.0, 0.0), (f.length, 0.0, 0.0), (f.length, b.width, 0.0), (0.0, b.width, 0.0)]);
    for h in &f.holes {
        let (y, r, layer) = (b.width / 2.0 + h.across, h.diameter / 2.0, layer(h));
        if h.slot > h.diameter {
            let (x0, x1) = (h.at - h.slot / 2.0 + r, h.at + h.slot / 2.0 - r);
            poly(&mut out, &layer, &[(x0, y - r, 0.0), (x1, y - r, 1.0), (x1, y + r, 0.0), (x0, y + r, 1.0)]);
        } else {
            let _ = write!(out, "0\nCIRCLE\n8\n{layer}\n10\n{:.3}\n20\n{y:.3}\n30\n0.0\n40\n{r:.3}\n", h.at);
        }
    }
    for fb in &f.bends {
        let _ = write!(out, "0\nLINE\n8\nBEND\n6\nDASHED\n10\n{0:.3}\n20\n0.000\n30\n0.0\n11\n{0:.3}\n21\n{1:.3}\n31\n0.0\n", fb.at, b.width);
        let edge = if fb.edgewise { " EDGE" } else { "" };
        let _ = write!(out, "0\nTEXT\n8\nBEND\n10\n{:.3}\n20\n{:.3}\n30\n0.0\n40\n3.0\n1\nB{} {}%%d R{}{edge}\n", fb.at, b.width + 2.0, fb.index + 1, num(fb.angle), num(fb.radius));
    }
    out.push_str("0\nENDSEC\n0\nEOF\n");
    out
}

/// The bar of a name or id; without one the only bar of the project.
pub fn find<'a>(prj: &'a Project, bar: Option<&str>) -> Result<&'a CopperBar, String> {
    let bars = &prj.layout.manufacturing.bars;
    match (bar, bars.as_slice()) {
        (_, []) => Err(tr("The project has no copper bars").to_string()),
        (None, [one]) => Ok(one),
        (None, _) => Err(tr("The project has several copper bars: name one or export them all").to_string()),
        (Some(n), _) => {
            let mut named = bars.iter().filter(|b| b.name == n || b.id.to_string() == n);
            match (named.next(), named.next()) {
                (Some(b), None) => Ok(b),
                (None, _) => Err(tr_fmt!("No copper bar {}", n)),
                _ => Err(tr_fmt!("Several copper bars are named {}: use the id", n)),
            }
        }
    }
}

/// All copper bars (of one enclosure) as DXF files `CAB1_L1.dxf` in a ZIP file.
pub fn zip(prj: &Project, enclosure: Option<&str>) -> Result<Vec<u8>, String> {
    let bars: Vec<&CopperBar> = prj.layout.manufacturing.bars.iter().filter(|b| enclosure.is_none_or(|e| e == b.enclosure)).collect();
    if bars.is_empty() {
        return Err(match enclosure {
            Some(e) => tr_fmt!("{} has no copper bars", e),
            None => tr("The project has no copper bars").to_string(),
        });
    }
    // Without a date: the same bars give the same file.
    let mut zip = ZipWriter::new("");
    let mut names = std::collections::BTreeSet::new();
    for b in bars {
        let mut name = format!("{}_{}", super::file_stem(&b.enclosure), super::file_stem(&b.name));
        if !names.insert(name.to_lowercase()) {
            name = format!("{name}_{}", b.id);
            names.insert(name.to_lowercase());
        }
        zip.add(&format!("{name}.dxf"), dxf(prj, b).as_bytes());
    }
    Ok(zip.finish())
}
