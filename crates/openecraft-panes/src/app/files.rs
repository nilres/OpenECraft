//! Files of the editor: saving, exports through the registry, imports of the files the
//! user opens (projects, parts, libraries, drawings, tables, …).

use super::*;
use openecraft_ui::part_editor as pe;

/// What an export or import on another thread brings back.
pub enum Done {
    /// The file name, the file type (title and extension) and the content.
    Export { name: String, title: String, extension: String, out: Result<Vec<u8>, String> },
    /// A model file read for the part it was chosen for.
    Model { name: String, model: Result<pe::Model, String> },
    /// Parts read from a parts file; `merge`: EPLAN data (EDZ, parts XML, enclosure
    /// package), merged into the parts already known.
    Parts { list: Result<Vec<parts::Part>, String>, merge: bool, source: openecraft_edz::report::Source },
    /// The sheets of a floor plan for a level (its id).
    FloorPlan { level: u64, name: String, sheets: Result<Vec<openecraft_scan::Sheet>, String> },
    /// Drawing files read for reference drawings.
    RefDrawings(Vec<super::ref_drawings_ui::Reading>),
}

/// Runs the exporter `e` on the project with its texts in `lang` (and an analysis in
/// that language).
pub fn export_in(prj: &Project, reports: Vec<openecraft_api::Report>, e: &openecraft_api::Exporter, lang: &str, args: &Map<String, serde_json::Value>) -> Result<openecraft_api::Export, String> {
    translation::with_language(prj, lang, |prj| {
        let mut an = Analysis::build(prj);
        an.set_reports(reports);
        (e.run)(prj, &an, &Args(args))
    })
}

/// What happens to the original of a project of an older file format that is upgraded
/// as it opens (D-R5); it picks the question.
pub enum Keep {
    /// A file or folder on this computer (its path): the original is kept beside it first.
    Backup(String),
    /// An archive, a file of the vault or one the browser cannot write: it stays as it is.
    Stays,
    /// A file or folder the browser writes back to: saving writes over it.
    Overwrites,
}

impl Keep {
    /// The question whether to upgrade the project `name` of the file format `from`.
    pub fn question(&self, name: &str, from: u32) -> String {
        let name = io::short_name(name);
        match self {
            Keep::Backup(path) => tr_fmt!("Upgrade {} from file format {} to {}? The original is kept as {}.", name, from, FORMAT, backup_name(path, from)),
            Keep::Stays => tr_fmt!("Upgrade {} from file format {} to {}? The original stays as it is.", name, from, FORMAT),
            Keep::Overwrites => tr_fmt!("Upgrade {} from file format {} to {}? Saving writes over the original: no backup is kept.", name, from, FORMAT),
        }
    }

    /// Keeps the original of the converted project `name` (`Backup`): the message for the
    /// opened project, or why the original could not be kept.
    pub fn keep(&self, name: &str, conv: &openecraft_core::archive::Conversion) -> Result<String, String> {
        let note = conv.message().unwrap_or_else(|| tr_fmt!("Opened {}", io::short_name(name)));
        let Keep::Backup(path) = self else { return Ok(note) };
        Ok(match openecraft_core::store::backup_original(std::path::Path::new(path), conv)? {
            Some(b) => tr_fmt!("{} (original kept as {})", note, io::short_name(&b.display().to_string())),
            None => note,
        })
    }
}

/// The name of the copy of the original of `path` (`store::backup_original`): of its
/// folder for a project folder or split project.
fn backup_name(path: &str, from: u32) -> String {
    let p = std::path::Path::new(path);
    let folder = openecraft_core::store::layout::is_manifest(p) || openecraft_core::store::is_split_index(p);
    let dir = p.parent().and_then(|d| d.file_name()).and_then(|d| d.to_str()).filter(|_| folder);
    format!("{}.format{}.bak", dir.unwrap_or(io::short_name(path)), from)
}

/// The extension Save suggests: a project folder (`.oecproj`, saved per operation) on the
/// desktop for a new project and for a project folder, the single file elsewhere (the web
/// editor downloads one file) and for a project opened from a file.
pub fn save_ext(file_name: Option<&str>, in_place: bool) -> &'static str {
    let folder = file_name.is_none_or(|f| openecraft_core::store::layout::is_manifest(std::path::Path::new(f)));
    if folder && in_place { openecraft_core::store::layout::EXT } else { PROJECT_EXT }
}
