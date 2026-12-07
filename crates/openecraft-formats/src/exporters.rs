//! The built-in exports that need this crate (PDF, DXF and DWG and the exchange files of the panel layout
//! and the harnesses in 3D, SolidCraft among them) as registry entries ([`Exporter`]). [`builtin`] is the whole list of
//! `openecraft_core::exporters::builtin` with them at their places in File › Export.

use openecraft_core::exporters::{output, pages, text, with_harnesses, with_layout, HARNESSES, OUTPUT, PAGES, PAGE_OPT};
use openecraft_core::ext::{Export, Exporter, Registry};
use openecraft_core::params::{optional, Args, Kind, Param};
use openecraft_i18n::tr_const;

const FILE: Param = optional("file", Kind::Str, tr_const!("File name written into the file header"));
const PDFA: Param = optional("pdfa", Kind::Bool, tr_const!("PDF/A-3b for archiving (fonts embedded, XMP metadata, sRGB output intent)"));
const SHEETS: Param = optional("sheets", Kind::Bool, tr_const!("A paper space layout per page (AutoCAD 2004) instead of the pages side by side in model space"));
const EXPLODE: Param = optional("explode", Kind::Bool, tr_const!("Symbols as single lines and texts instead of blocks with their device tags and connection points as attributes"));
const REFERENCE: Param = optional("reference", Kind::Str, tr_const!("Reference drawing (name or id): the page that has it in its coordinates, for the other trade to take in as an external reference"));
const WITH_REFERENCE: Param = optional("with_reference", Kind::Bool, tr_const!("With the reference drawings themselves (with reference)"));
const LAYERS: Param = optional("layers", Kind::Bool, tr_const!("Layers a viewer can switch (one per drawing layer or kind of line)"));

/// The page and the reference drawing of the option `reference`, if given.
fn in_reference(prj: &openecraft_core::model::Project, a: &Args) -> Result<Option<(usize, u64)>, String> {
    let Some(key) = a.str("reference").filter(|k| !k.trim().is_empty()) else { return Ok(None) };
    let page = match a.str("page") {
        Some(_) => pages(prj, a)?.first().copied(),
        None => None,
    };
    openecraft_core::ref_drawing::on_page(prj, page, key).map(Some)
}

fn file_name<'a>(a: &'a Args, default: &'a str) -> &'a str {
    a.str("file").filter(|f| !f.trim().is_empty()).unwrap_or(default)
}

/// The entries of this crate with the entry of the core list each follows.
const PLACES: &[(&str, &str)] = &[
    ("pdf", "html"),
    ("dxf", "pdf"),
    ("dwg", "dxf"),
    ("harness_gltf", "wire_rittal"),
    ("harness_jt", "harness_gltf"),
    ("harness_solidcraft", "harness_jt"),
    ("gltf", "marking_xlsx"),
    ("step", "gltf"),
    ("iges", "step"),
    ("ifc", "iges"),
    ("jt", "ifc"),
    ("parasolid", "jt"),
    ("solidcraft", "parasolid"),
];

fn entries() -> Vec<Exporter> {
    let mut reg = Registry::default();
    reg.exporter_with("pdf", tr_const!("PDF document (bookmarks, linked cross references)"), "pdf", false, vec![PAGES, PDFA, LAYERS, OUTPUT], text(|prj, an, a| {
        let options = crate::pdf::Options { pdfa: a.flag("pdfa"), layers: a.flag("layers"), output: output(a)? };
        Ok(crate::pdf::document_pages_with(prj, an, &openecraft_core::page_select::parse(prj, a.str("pages").unwrap_or_default())?, options))
    }))
    .exporter_with("dxf", tr_const!("DXF drawing"), "dxf", false, vec![PAGE_OPT, SHEETS, EXPLODE, REFERENCE, WITH_REFERENCE], text(|prj, an, a| {
        let (pages, blocks) = (pages(prj, a)?, !a.flag("explode"));
        if let Some((page, id)) = in_reference(prj, a)? {
            return crate::dwg::ascii_dxf(&crate::dwg::reference_drawing(prj, an, page, id, a.flag("with_reference"), blocks)?);
        }
        if a.flag("sheets") { crate::dwg::sheets_dxf(prj, an, &pages, blocks) } else { crate::dwg::pages_dxf_2004(prj, an, &pages, blocks) }
    }))
    .exporter_with("dwg", tr_const!("DWG drawing"), "dwg", true, vec![PAGE_OPT, SHEETS, EXPLODE, REFERENCE, WITH_REFERENCE], |prj, an, a| {
        let (pages, blocks) = (pages(prj, a)?, !a.flag("explode"));
        if let Some((page, id)) = in_reference(prj, a)? {
            let doc = crate::dwg::reference_drawing(prj, an, page, id, a.flag("with_reference"), blocks)?;
            return acadrust::DwgWriter::write_to_vec(&doc).map(Export::Binary).map_err(|e| openecraft_i18n::tr_fmt!("DWG export failed: {}", e));
        }
        if a.flag("sheets") { crate::dwg::sheets_dwg(prj, an, &pages, blocks) } else { crate::dwg::pages_dwg_with(prj, an, &pages, blocks) }.map(Export::Binary)
    })
    .exporter_with("harness_gltf", tr_const!("Harnesses in 3D (glTF)"), "gltf", false, vec![HARNESSES], text(|prj, an, a| {
        with_harnesses(prj)?;
        crate::export3d::harness_gltf(prj, an, a.str("harness"))
    }))
    .exporter_with("harness_jt", tr_const!("Harnesses in 3D (JT)"), "jt", true, vec![HARNESSES], |prj, an, a| {
        with_harnesses(prj)?;
        crate::export3d::harness_jt(prj, an, a.str("harness")).map(Export::Binary)
    })
    .exporter_with("harness_solidcraft", tr_const!("Harnesses in 3D (SolidCraft)"), "sc", true, vec![HARNESSES], |prj, an, a| {
        with_harnesses(prj)?;
        crate::export3d::harness_solidcraft(prj, an, a.str("harness")).map(Export::Binary)
    })
    .exporter_with("gltf", tr_const!("Panel layout in 3D (glTF)"), "gltf", false, vec![], text(|prj, _, _| {
        with_layout(prj)?;
        Ok(crate::export3d::gltf(prj))
    }))
    .exporter_with("step", tr_const!("Panel layout in 3D (STEP)"), "stp", false, vec![FILE], text(|prj, _, a| {
        with_layout(prj)?;
        Ok(crate::export3d::step(prj, file_name(a, "panel.stp")))
    }))
    .exporter_with("iges", tr_const!("Panel layout in 3D (IGES)"), "igs", false, vec![FILE], text(|prj, _, a| {
        with_layout(prj)?;
        Ok(crate::export3d::iges(prj, file_name(a, "panel.igs")))
    }))
    .exporter_with("ifc", tr_const!("Panel layout in 3D (IFC)"), "ifc", false, vec![FILE], text(|prj, _, a| {
        with_layout(prj)?;
        Ok(crate::export3d::ifc(prj, file_name(a, "panel.ifc")))
    }))
    .exporter_with("jt", tr_const!("Panel layout in 3D (JT)"), "jt", true, vec![], |prj, _, _| {
        with_layout(prj)?;
        Ok(Export::Binary(crate::export3d::jt(prj)))
    })
    .exporter_with("parasolid", tr_const!("Panel layout in 3D (Parasolid XT)"), "x_t", false, vec![], text(|prj, _, _| {
        with_layout(prj)?;
        Ok(crate::export3d::parasolid(prj))
    }))
    .exporter_with("solidcraft", tr_const!("Panel layout in 3D (SolidCraft)"), "sc", true, vec![], |prj, _, _| {
        with_layout(prj)?;
        Ok(Export::Binary(crate::export3d::solidcraft(prj)))
    });
    reg.exporters
}

/// The built-in exports in the order of File › Export.
pub fn builtin() -> Vec<Exporter> {
    let mut all = openecraft_core::exporters::builtin();
    for (entry, (name, after)) in entries().into_iter().zip(PLACES) {
        debug_assert_eq!(&entry.name, name);
        let at = all.iter().position(|e| e.name == *after).expect("the entry it follows") + 1;
        all.insert(at, entry);
    }
    all
}

#[cfg(test)]
mod tests;
