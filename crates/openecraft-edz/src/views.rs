//! CAD packages of manufacturers and CAD portals: a ZIP archive with the views of a part as drawings
//! (`<name>_front.dxf`, `<name>_left.dxf`, …), its STEP model and sometimes an EDZ file, those in a ZIP archive of their own
//! or not. The front gives width, height and the front view, a side the depth. The views of an enclosure come with those of
//! its mounting plate (`CAD_MPL_…`) and its gland plate (`CAD_FPL_…`).

use crate::archive::{file_name, Edz, EdzFile};
use crate::drawing::{size, Drawing};
use crate::package::StepReader;
use openecraft_core::symlib::UserSymbol;
use openecraft_i18n::{tr, tr_fmt};
use openecraft_parts::portal::AttachmentKind;
use openecraft_parts::{Manufacturers, Part, TopGroup};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

const SIDES: [&str; 6] = ["front", "back", "left", "right", "top", "bottom"];
const PLATE: &str = "CAD_MPL_";
const GLAND_PLATE: &str = "CAD_FPL_";
/// How far the size of what was read may be from the size the file states, mm.
const EXACT: f32 = 0.5;

/// What a drawing of the package shows: the prefix of its part of an enclosure, the name of the body and the side.
fn view(path: &str) -> Option<(&'static str, &str, &'static str)> {
    let name = file_name(path);
    let stem = name.get(..name.len().checked_sub(4)?).filter(|_| name.to_lowercase().ends_with(".dxf"))?;
    let (body, side) = stem.rsplit_once('_')?;
    let side = SIDES.into_iter().find(|s| s.eq_ignore_ascii_case(side))?;
    let part = [PLATE, GLAND_PLATE].into_iter().find(|p| body.get(..p.len()).is_some_and(|b| b.eq_ignore_ascii_case(p))).unwrap_or("");
    Some((part, &body[part.len()..], side)).filter(|v| !v.1.is_empty())
}

fn has_ending(path: &str, endings: &[&str]) -> bool {
    let path = path.to_lowercase();
    endings.iter().any(|e| path.ends_with(e))
}

/// The bodies with their sides.
fn bodies<'a>(names: impl Iterator<Item = &'a str>) -> BTreeMap<&'a str, BTreeSet<&'static str>> {
    let mut out: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for (_, body, side) in names.filter_map(view).filter(|v| v.0.is_empty()) {
        out.entry(body).or_default().insert(side);
    }
    out
}

/// The archive with these files is a CAD package.
pub(crate) fn is_package<'a>(names: impl Iterator<Item = &'a str> + Clone) -> bool {
    names.clone().any(|n| has_ending(n, &[".stp", ".step"])) || bodies(names).values().any(|s| s.contains("front") && s.len() > 1)
}

/// The number a file name stands for, without the count CAD portals add (`1500.000 (2)`).
fn number_of(body: &str) -> String {
    match body.rsplit_once('(') {
        Some((number, count)) if count.strip_suffix(')').is_some_and(|c| !c.is_empty() && c.bytes().all(|b| b.is_ascii_digit())) => number.trim().to_string(),
        _ => body.trim().to_string(),
    }
}

/// The views of a body: width, height, depth; what the drawing states but was not read is no size.
struct Views<'a> {
    of: BTreeMap<(&'static str, &'static str), (&'a str, Drawing)>,
    problems: Vec<(String, String)>,
}

impl<'a> Views<'a> {
    fn read(files: &'a [(String, Vec<u8>)], body: &str) -> Views<'a> {
        let mut out = Views { of: BTreeMap::new(), problems: Vec::new() };
        for (path, data) in files {
            let Some((part, _, side)) = view(path).filter(|v| v.1 == body || !v.0.is_empty()) else { continue };
            match Drawing::read(data).and_then(|d| d.bounds().map(|_| d).ok_or_else(|| tr("The drawing is empty").to_string())) {
                Ok(d) => {
                    out.of.insert((part, side), (path, d));
                }
                Err(error) => out.problems.push((file_name(path).to_string(), error)),
            }
        }
        out
    }

    /// Width and height of the first of these views there is.
    fn size(&mut self, part: &'static str, sides: &[&'static str]) -> Option<(&'static str, [f32; 2])> {
        let side = sides.iter().copied().find(|s| self.of.contains_key(&(part, *s)))?;
        let (path, d) = &self.of[&(part, side)];
        let (w, h) = size(d.bounds()?);
        let mut out = [w, h];
        if let Some((sw, sh)) = d.stated {
            for (own, stated) in out.iter_mut().zip([sw, sh]) {
                if (*own - stated).abs() > EXACT {
                    self.problems.push((file_name(path).to_string(), tr_fmt!("The drawing states {} mm, but its lines are {} mm long: the size is left open", round(stated), round(*own))));
                    *own = 0.0;
                }
            }
        }
        Some((side, out))
    }
}

fn round(v: f32) -> f32 {
    (v * 1000.0).round() / 1000.0
}

/// Gives the part its size and its front view.
fn add_views(part: &mut Part, files: &[(String, Vec<u8>)], body: &str) {
    let mut views = Views::read(files, body);
    let front = views.size("", &["front"]);
    if let Some((_, [w, h])) = front {
        (part.width, part.height) = (round(w), round(h));
        part.model_2d = views.of[&("", "front")].1.model().map(Into::into);
    }
    part.depth = match views.size("", &["left", "right"]) {
        Some((_, [depth, _])) => round(depth),
        None => views.size("", &["top", "bottom"]).map_or(0.0, |(_, [_, depth])| round(depth)),
    };
    // Only what is clearly smaller than the front is the plate in the enclosure.
    if let (Some((_, [w, h])), Some((_, [pw, ph]))) = (front, views.size(PLATE, &["front"])) {
        if pw > 0.0 && ph > 0.0 && pw <= w - 20.0 && ph <= h - 20.0 {
            let tenth = |v: f32| (v * 10.0).round() / 10.0;
            part.set_tech_value("Mounting size", Some(&format!("{} x {}", tenth(pw), tenth(ph))));
        }
    }
    for (source, error) in views.problems {
        part.eplan_variants.push(json!({"source": source, "error": error}).into());
    }
}

/// Reads a CAD package, its STEP model with `step` (none: it is only kept as a file).
pub(crate) fn read(files: &[(String, Vec<u8>)], step: Option<StepReader>, mappings: &[UserSymbol], makers: &Manufacturers) -> Result<Edz, String> {
    let of = |endings: &'static [&'static str]| files.iter().filter(move |(n, _)| has_ending(n, endings));
    let bodies = bodies(files.iter().map(|(n, _)| n.as_str()));
    let stem = |path: &str| file_name(path).rsplit_once('.').map_or(path, |(s, _)| s).to_string();
    let models: Vec<&(String, Vec<u8>)> = of(&[".stp", ".step"]).filter(|(n, _)| ![PLATE, GLAND_PLATE].iter().any(|p| file_name(n).starts_with(p))).collect();
    // The model of the package: the only one beside those of plates, or the one named as the views.
    let model = match &models[..] {
        [one] => Some(*one),
        several => {
            let mut named = several.iter().filter(|(n, _)| bodies.contains_key(stem(n).as_str()));
            named.next().filter(|_| named.next().is_none()).copied()
        }
    };
    let body = match (&model, bodies.len()) {
        (Some((path, _)), n) if n != 1 => bodies.keys().copied().find(|b| *b == stem(path)),
        _ => bodies.keys().next().copied().filter(|_| bodies.len() == 1),
    };
    let edz: Vec<&(String, Vec<u8>)> = of(&[".edz"]).collect();
    let mut out = match &edz[..] {
        // The EDZ file knows the part better than the drawings.
        [(_, data)] => crate::archive::read_with_library(data, mappings, makers)?,
        // Those of several EDZ files are parts of their own: whose the model is is not said.
        [_, _, ..] => return Err(tr("The package holds several models or views: which one is the part is not clear").to_string()),
        _ => {
            let number = body.map(number_of).or_else(|| model.map(|(n, _)| number_of(&stem(n)))).filter(|n| !n.is_empty()).ok_or_else(|| tr("The package holds several models or views: which one is the part is not clear").to_string())?;
            let mut part = Part { type_number: number.clone(), order_number: number.clone(), number, top_group: TopGroup::Mechanics, ..Part::default() };
            // Plates of an enclosure, or all six sides without a model, as the packages of enclosures come.
            let names = || files.iter().filter_map(|(n, _)| view(n));
            if names().any(|v| !v.0.is_empty()) || (model.is_none() && body.is_some_and(|b| bodies[b].len() == SIDES.len())) {
                (part.group, part.subgroup) = ("Mounting".into(), "Enclosure".into());
                part.description = tr_fmt!("Enclosure {}", part.number);
            }
            Edz { parts: vec![part], files: Vec::new() }
        }
    };
    // Several parts of an EDZ file: whose the model and the views are is not said.
    let [part] = &mut out.parts[..] else { return Ok(out) };
    let own = part.eplan_variants.len();
    if let Some(body) = body {
        if part.model_2d.is_none() && part.width <= 0.0 {
            add_views(part, files, body);
        }
    }
    if let (Some((path, data)), Some(read), None) = (model, step, &part.model_3d) {
        match read(data, &crate::package::is_restricted_area) {
            Ok(mut mesh) => {
                mesh.normalize();
                part.model_3d = Some(mesh.into());
            }
            Err(error) => part.eplan_variants.push(json!({"source": file_name(path), "error": error}).into()),
        }
    }
    if model.is_none() && models.len() > 1 {
        part.eplan_variants.push(json!({"source": file_name(&models[0].0), "error": tr_fmt!("{} models in the package: none is the one of the part for sure", models.len())}).into());
    }
    if own == 0 && part.source_data.is_none() {
        part.source_data = Some(json!({"source": "CAD package"}).into());
    }
    for (path, data) in files.iter().filter(|(n, _)| !has_ending(n, &[".txt", ".edz"])) {
        let name = file_name(path);
        if !out.files.iter().any(|f| f.name == name) {
            out.files.push(EdzFile { part: part.number.clone(), name: name.to_string(), kind: AttachmentKind::guess(name), data: data.clone() });
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests;
