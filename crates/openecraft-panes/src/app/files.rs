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

/// The message for an opened project file. The original of a converted file stays as
/// `<file>.format<N>.bak` (an archive is never overwritten, so it needs none); a
/// backup that fails is told, because the next save replaces the only original.
pub fn opened_note(name: &str, bytes: &[u8], conv: &openecraft_core::archive::Conversion, is_archive: bool) -> String {
    let note = conv.message().unwrap_or_else(|| tr_fmt!("Opened {}", io::short_name(name)));
    if is_archive {
        return note;
    }
    let path = std::path::Path::new(name);
    let backup = if openecraft_core::store::layout::is_manifest(path) { openecraft_core::store::layout::backup_original(path, conv) } else { openecraft_core::archive::backup_original(path, bytes, conv) };
    match backup {
        Ok(Some(b)) => tr_fmt!("{} (original kept as {})", note, io::short_name(&b.display().to_string())),
        Ok(None) => note,
        Err(e) => tr_fmt!("{} (the original could not be kept: {})", note, e),
    }
}

/// The extension Save suggests: a project folder (`.oecproj`, saved per operation) on the
/// desktop for a new project and for a project folder, the single file elsewhere (the web
/// editor downloads one file) and for a project opened from a file.
pub fn save_ext(file_name: Option<&str>, in_place: bool) -> &'static str {
    let folder = file_name.is_none_or(|f| openecraft_core::store::layout::is_manifest(std::path::Path::new(f)));
    if folder && in_place { openecraft_core::store::layout::EXT } else { PROJECT_EXT }
}
