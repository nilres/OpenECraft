//! ZIP archives chosen as parts file, as manufacturers offer them for download. The files
//! inside decide what an archive is: with a bill of materials it is an enclosure package
//! ([`crate::package`]). Asset Administration Shells ([`crate::aasx`]), DXF packages of the EPLAN Data Portal
//! ([`crate::portal`]), packages of WSCAD Universe ([`crate::wscad`]) and CAD packages ([`crate::views`]) are
//! known by the names of their files. In any other archive the EDZ files, EPLAN parts XML (with the macros and
//! pictures beside it), BMEcat, CSV and JSON files are read as if they were chosen
//! themselves. Of a part in several of them the first is taken, in this order. ZIP
//! archives inside are not opened, except EDZ files written as ZIP and those a CAD package is made of.

use crate::archive::{file_name, read_files, text, unpack_with_limit, Edz, MACRO_EXTENSIONS, MAX_UNPACKED};
use crate::package::{self, StepReader};
use openecraft_core::symlib::UserSymbol;
use openecraft_core::zip;
use openecraft_i18n::{tr, tr_fmt};
use openecraft_parts::Manufacturers;
use std::collections::HashSet;

/// Most files an archive may have.
pub const MAX_FILES: usize = 10_000;

/// Names an error lists, and characters of each.
const LISTED: usize = 5;
const NAME_CHARS: usize = 60;

/// What a ZIP archive with parts is, by the names of its files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// The package of an enclosure configurator, with a bill of materials.
    Configurator,
    /// An Asset Administration Shell.
    Shell,
    /// A DXF package of the EPLAN Data Portal.
    PortalDrawings,
    /// Packages of WSCAD Universe.
    Wscad,
    /// Views or a STEP model of a part, with its EDZ file or not.
    Cad,
}

impl Format {
    fn of<'a>(names: impl Iterator<Item = &'a str> + Clone) -> Option<Format> {
        if names.clone().any(package::is_bill_of_materials) {
            Some(Format::Configurator)
        } else if crate::aasx::is_package(names.clone()) {
            Some(Format::Shell)
        } else if crate::portal::is_package(names.clone()) {
            Some(Format::PortalDrawings)
        } else if crate::wscad::is_package(names.clone()) {
            Some(Format::Wscad)
        } else {
            crate::views::is_package(names).then_some(Format::Cad)
        }
    }

    /// The format of the archive; none for one that is read by the files in it.
    pub fn of_archive(bytes: &[u8]) -> Option<Format> {
        let names = names(bytes).ok()?;
        Format::of(names.iter().map(String::as_str)).or_else(|| nested(bytes, &names, MAX_UNPACKED).ok().flatten().map(|_| Format::Cad))
    }
}

/// The paths in the archive; some programs write them with backslashes.
fn names(bytes: &[u8]) -> Result<Vec<String>, String> {
    Ok(zip::names(bytes)?.into_iter().map(|n| n.replace('\\', "/")).collect())
}

type Files = Vec<(String, Vec<u8>)>;

fn is_zip(path: &str) -> bool {
    extension(path) == "zip"
}

/// All files of the archive.
fn unpack(bytes: &[u8], limit: u64) -> Result<Files, String> {
    let files = zip::read_zip_where(bytes, limit as usize, &|_| true)?;
    Ok(files.into_iter().map(|(path, data)| (path.replace('\\', "/"), data)).filter(|(path, _)| !path.ends_with('/')).collect())
}

/// The files of a CAD package, with those of the ZIP archives in it: CAD portals pack each format on its own. None if the
/// archives in it are no CAD package.
fn nested(bytes: &[u8], names: &[String], limit: u64) -> Result<Option<Files>, String> {
    let known = Format::of(names.iter().map(String::as_str)) == Some(Format::Cad);
    if !known && !names.iter().any(|n| is_zip(n)) {
        return Ok(None);
    }
    let files = unpack(bytes, limit)?;
    let mut left = limit - files.iter().map(|(_, data)| data.len() as u64).sum::<u64>();
    let mut out = Files::new();
    for (path, data) in files {
        match is_zip(&path).then(|| unpack(&data, left)) {
            Some(Ok(inner)) => {
                left -= inner.iter().map(|(_, data)| data.len() as u64).sum::<u64>();
                out.extend(inner.into_iter().map(|(name, data)| (format!("{path}/{name}"), data)));
            }
            _ => out.push((path, data)),
        }
    }
    let cad = known || Format::of(out.iter().map(|(n, _)| n.as_str())) == Some(Format::Cad);
    Ok(cad.then_some(out))
}

/// Reads the parts of a ZIP archive that is no EDZ file ([`package::is_zip`]); `step` reads
/// the STEP model of an enclosure package, `mappings` are the definitions of symbols the
/// macros only name, `makers` the manufacturers of the parts database.
pub fn read(bytes: &[u8], step: Option<StepReader>, mappings: &[UserSymbol], makers: &Manufacturers) -> Result<Edz, String> {
    read_with_limit(bytes, step, mappings, makers, MAX_UNPACKED)
}

fn extension(path: &str) -> String {
    file_name(path).rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default()
}

/// The names of the files as an error lists them.
fn listed<'a>(paths: impl Iterator<Item = &'a str>) -> String {
    let mut names: Vec<String> = paths.map(file_name).filter(|n| !n.is_empty()).take(LISTED + 1).map(|n| n.chars().take(NAME_CHARS).collect()).collect();
    if names.len() > LISTED {
        names[LISTED] = "…".into();
    }
    names.join(", ")
}

/// The parts read so far and their numbers.
#[derive(Default)]
struct Found {
    edz: Edz,
    numbers: HashSet<String>,
}

impl Found {
    fn add(&mut self, mut edz: Edz) {
        edz.parts.retain(|p| !p.number.is_empty() && !self.numbers.contains(&p.number));
        edz.files.retain(|f| !self.numbers.contains(&f.part));
        self.numbers.extend(edz.parts.iter().map(|p| p.number.clone()));
        self.edz.parts.append(&mut edz.parts);
        self.edz.files.append(&mut edz.files);
    }
}

/// `limit`: the most the archive and the EDZ files in it may unpack to together.
fn read_with_limit(bytes: &[u8], step: Option<StepReader>, mappings: &[UserSymbol], makers: &Manufacturers, limit: u64) -> Result<Edz, String> {
    let names = names(bytes)?;
    if names.len() > MAX_FILES {
        return Err(tr_fmt!("The ZIP archive has more than {} files", MAX_FILES));
    }
    match Format::of(names.iter().map(String::as_str)) {
        Some(Format::Configurator) => return package::read(bytes, step, makers),
        Some(Format::Shell) => return crate::aasx::read(&unpack(bytes, limit)?, step),
        Some(Format::PortalDrawings) => return crate::portal::read(&unpack(bytes, limit)?),
        Some(Format::Wscad) => return crate::wscad::read(bytes),
        Some(Format::Cad) | None => {}
    }
    let Some(files) = nested(bytes, &names, limit)? else { return data_files(bytes, &names, (mappings, makers), limit) };
    // Data beside the views and models tell more of the parts than those.
    if names.iter().any(|n| matches!(extension(n).as_str(), "xml" | "csv" | "json")) {
        if let Ok(edz) = data_files(bytes, &names, (mappings, makers), limit) {
            return Ok(edz);
        }
    }
    crate::views::read(&files, step, mappings, makers).or_else(|e| data_files(bytes, &names, (mappings, makers), limit).map_err(|_| e))
}

/// The parts of the files with data in the archive.
fn data_files(bytes: &[u8], names: &[String], (mappings, makers): (&[UserSymbol], &Manufacturers), limit: u64) -> Result<Edz, String> {
    let is_macro = |path: &str| MACRO_EXTENSIONS.contains(&extension(path).as_str());
    // Macros come with the data sheets their parts XML names.
    let with_macros = names.iter().any(|n| is_macro(n)) && names.iter().any(|n| extension(n) == "xml");
    let wanted = |path: &str| (with_macros && !is_zip(path)) || is_macro(path) || matches!(extension(path).as_str(), "edz" | "xml" | "csv" | "json" | "png" | "jpg" | "jpeg");
    let files = zip::read_zip_where(bytes, limit as usize, &wanted)?;
    let mut left = limit - files.iter().map(|(_, data)| data.len() as u64).sum::<u64>();
    let mut found = Found::default();
    // EPLAN parts XML with its companions.
    let mut eplan = Files::new();
    let (mut eplan_parts, mut bmecat, mut tables) = (0, Vec::new(), Vec::new());
    for (path, data) in files {
        let path = path.replace('\\', "/");
        let name = file_name(&path);
        let named = |e: String| format!("{name}: {e}");
        match extension(&path).as_str() {
            "edz" if crate::is_edz(&data) => {
                let inside = unpack_with_limit(&data, left).map_err(named)?;
                left -= inside.iter().map(|(_, data)| data.len() as u64).sum::<u64>();
                found.add(read_files(inside, mappings, makers).map_err(named)?);
            }
            "xml" => {
                let content = text(&data);
                if openecraft_parts::is_bmecat(&content) {
                    bmecat.push((name.to_string(), content));
                } else if openecraft_parts::is_eplan_xml(&content) || content.contains("<partsmanagement") {
                    eplan_parts += content.matches("P_ARTICLE_PARTNR=").count();
                    eplan.push((path, data));
                }
            }
            "csv" | "json" => tables.push((name.to_string(), text(&data))),
            _ => eplan.push((path, data)),
        }
    }
    if eplan_parts > 0 {
        let documents = listed(eplan.iter().map(|(path, _)| path.as_str()).filter(|path| extension(path) == "xml"));
        // All files belong to a single part, as in an EDZ file; those of several belong to the parts that name them.
        let folder = |path: &str| match extension(path).as_str() {
            "xml" => "partxml",
            "png" | "jpg" | "jpeg" => "picture",
            _ if is_macro(path) => "macro",
            _ => "document",
        };
        let edz = if eplan_parts == 1 { read_files(eplan.into_iter().map(|(path, data)| (format!("items/{}/{}", folder(&path), file_name(&path)), data)).collect(), mappings, makers) } else { crate::folder::read_package(eplan, mappings, makers) };
        found.add(edz.map_err(|e| format!("{documents}: {e}"))?);
    }
    for (name, content) in bmecat {
        let parts = openecraft_parts::import(&content).map_err(|e| format!("{name}: {e}"))?;
        found.add(Edz { parts, files: Vec::new() });
    }
    // A CSV or JSON file may be anything: one that is no parts file matters only without other parts.
    let mut error = None;
    for (name, content) in tables {
        match openecraft_parts::import(&content) {
            Ok(parts) => found.add(Edz { parts, files: Vec::new() }),
            Err(e) => error = error.or(Some(format!("{name}: {e}"))),
        }
    }
    if !found.edz.parts.is_empty() {
        return Ok(found.edz);
    }
    let macros = listed(names.iter().map(String::as_str).filter(|n| is_macro(n)));
    if !macros.is_empty() {
        return Err(tr_fmt!("The ZIP archive holds EPLAN macros but no parts data: {}. A macro is the drawing of a part, not the part itself. Import the EDZ file or the parts XML of the part, or unpack the macro and import it as symbol library.", macros));
    }
    if let Some(error) = error {
        return Err(error);
    }
    let files = listed(names.iter().map(String::as_str));
    if files.is_empty() {
        return Err(tr("The ZIP archive is empty").to_string());
    }
    Err(tr_fmt!("The ZIP archive holds no parts data (EDZ, EPLAN XML, BMEcat, CSV or JSON), only: {}", files))
}

#[cfg(test)]
mod tests;
