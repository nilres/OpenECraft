//! Projects of other electrical CAD programs that are read into a [`Source`] first.

use crate::ext::Imported;
use openecraft_core::zip::read_zip;
use openecraft_i18n::{tr, tr_fmt};
use openecraft_import::model::Source;
use openecraft_import::report;

fn finished(src: Source) -> Result<Imported, String> {
    report::imported(&src).map(|(project, left_out)| Imported { project, left_out })
}

pub(super) fn eplan(bytes: &[u8]) -> Result<Imported, String> {
    finished(openecraft_eplan::import::read(bytes, "")?)
}

pub(super) fn epdz(bytes: &[u8]) -> Result<Imported, String> {
    finished(openecraft_eplan::export::read(bytes, "")?)
}

pub(super) fn eplan_aml(bytes: &[u8]) -> Result<Imported, String> {
    if !openecraft_eplan::automation::is_export(bytes) {
        return Err(tr("The file holds the hardware of a PLC, not a project: import it into an open project with its PLC").into());
    }
    finished(openecraft_eplan::automation::read(bytes, "")?)
}

pub(super) fn splan(bytes: &[u8]) -> Result<Imported, String> {
    finished(openecraft_splan::source::source(&openecraft_splan::file::read(bytes)?, ""))
}

/// The page alone: what its devices are stands in the database of the project.
pub(super) fn wscad_page(bytes: &[u8]) -> Result<Imported, String> {
    finished(openecraft_wscad::source::source(openecraft_wscad::project::read_page(bytes, "1.wsELD")?, ""))
}

pub(super) fn see(bytes: &[u8]) -> Result<Imported, String> {
    finished(openecraft_see::read(bytes, "")?)
}

pub(super) fn qet(bytes: &[u8]) -> Result<Imported, String> {
    finished(openecraft_qet::read(bytes, "")?)
}

pub(super) fn fluidsim(bytes: &[u8]) -> Result<Imported, String> {
    finished(openecraft_fluidsim::source::source(bytes, "")?)
}

pub(super) fn tia(bytes: &[u8]) -> Result<Imported, String> {
    finished(openecraft_tia::source::source(bytes, "")?)
}

pub(super) fn kicad(bytes: &[u8]) -> Result<Imported, String> {
    let text = String::from_utf8_lossy(bytes).into_owned();
    finished(openecraft_kicad::kicad::sch::source(&[("schematic.kicad_sch".to_string(), text)], None, "")?)
}

/// The project a PDF file shows, or the project of another program attached to it: that says more than the drawing.
pub(super) fn pdf(bytes: &[u8]) -> Result<Imported, String> {
    let doc = openecraft_pdf_import::document::read(bytes)?;
    for a in &doc.attachments {
        let name = a.name.to_lowercase();
        let read: fn(&[u8]) -> Result<Imported, String> = match name.rsplit_once('.').map(|n| n.1) {
            Some("qet" | "qetz") => qet,
            Some("zw1") => eplan,
            Some("epdz") => epdz,
            Some("epj") => |b| crate::epj::import(b).map(|i| Imported { project: i.project, left_out: i.left_out }),
            Some("epr") => |b| crate::epr::import_with(b, crate::epr::Options::default()).map(|i| Imported { project: i.project, left_out: i.left_out }),
            Some("wsprax") => folder,
            Some("circ") => fluidsim,
            Some("spl8") => splan,
            Some("sep") => see,
            Some("kicad_sch") => kicad,
            _ => continue,
        };
        if let Ok(mut project) = read(&a.data) {
            project.left_out.insert(0, tr_fmt!("Read from the project file {} attached to the PDF, not from its drawing", a.name));
            return Ok(project);
        }
    }
    finished(openecraft_pdf_import::source::source(&doc, ""))
}

/// The folder of a project as an archive: its files say of which program.
pub(super) fn folder(bytes: &[u8]) -> Result<Imported, String> {
    let files = read_zip(bytes)?;
    let has = |ends: &[&str]| files.iter().any(|(name, _)| ends.iter().any(|end| name.to_lowercase().ends_with(end)));
    if has(&["function.eod", ".zw1"]) {
        return eplan(bytes);
    }
    // One project for each import: the others are named.
    let others = |end: &str| -> Vec<String> {
        let names = files.iter().map(|(name, _)| name).filter(|name| name.to_lowercase().ends_with(end));
        names.skip(1).map(|name| tr_fmt!("Another project in the archive is not read, import it by itself: {}", name)).collect()
    };
    if let Some((_, data)) = files.iter().find(|(name, _)| name.to_lowercase().ends_with(".epj")) {
        // Only the symbol libraries say where the connection points are.
        if has(&[".sdb/variant.eod"]) {
            return eplan(bytes);
        }
        return crate::epj::import(data).map(|i| Imported { project: i.project, left_out: [others(".epj"), i.left_out].concat() });
    }
    if let Some((_, data)) = files.iter().find(|(name, _)| name.to_lowercase().ends_with(".epdz")) {
        return epdz(data).map(|i| Imported { left_out: [others(".epdz"), i.left_out].concat(), ..i });
    }
    if has(&["wscad6.db"]) {
        let files = openecraft_wscad::project::Files::of_project(files)?;
        return finished(openecraft_wscad::source::source(openecraft_wscad::project::read(&files)?, ""));
    }
    if has(&[".kicad_sch"]) {
        let sheets: Vec<(String, String)> = files.iter().filter(|(name, _)| name.to_lowercase().ends_with(".kicad_sch")).map(|(name, data)| (name.clone(), String::from_utf8_lossy(data).into_owned())).collect();
        // The first sheet has the name of the project.
        let project = files.iter().find_map(|(name, _)| name.strip_suffix(".kicad_pro")).map(|stem| format!("{stem}.kicad_sch"));
        let root = project.as_deref().filter(|root| sheets.iter().any(|(name, _)| name == root));
        let mut read = finished(openecraft_kicad::kicad::sch::source(&sheets, root, "")?)?;
        if has(&[".kicad_pcb"]) {
            read.left_out.push(tr("The circuit board (.kicad_pcb): only the schematic is read; a board comes into the project as a device from its netlist").to_string());
        }
        return Ok(read);
    }
    if has(&[".wdp", ".dwg"]) && openecraft_acade::is_project(&files) {
        return finished(openecraft_acade::read(files, "")?);
    }
    if has(&[".circ"]) {
        return fluidsim(bytes);
    }
    if has(&[".elmt"]) {
        return finished(openecraft_qet::read_elements(&files, "")?);
    }
    if has(&[".xml", ".xlsx"]) {
        return tia(bytes);
    }
    Err(tr("The archive holds no project of a program that can be read").to_string())
}
