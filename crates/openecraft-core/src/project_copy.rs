//! Copies of a project (roadmap F01.5, in the spirit of EPLAN's Copy project): the whole
//! project, the project without its report pages, its header data only (properties,
//! settings and master data, one empty page) or its header data with the pages drawn by
//! hand ([`Scope`]). [`copy`] makes the copy in memory, [`copy_into`] copies a project
//! file, folder or archive on disk into a folder, also several in a row, [`write_copy`]
//! writes a copy made in memory there.

use crate::archive;
use crate::model::{PageKind, Project};
use crate::projects;
use openecraft_i18n::{tr, tr_fmt};
use std::path::{Path, PathBuf};

/// What a copy holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Scope {
    /// The whole project.
    #[default]
    Full,
    /// Everything but the report pages.
    WithoutReports,
    /// Project properties, settings and master data: one empty page, nothing placed.
    HeaderOnly,
    /// The header data and the interactive pages: no report pages, drilling patterns or
    /// model views, the pages the program draws.
    InteractivePages,
}

impl Scope {
    pub const ALL: [Scope; 4] = [Scope::Full, Scope::WithoutReports, Scope::HeaderOnly, Scope::InteractivePages];

    /// Name in the command line and the MCP server.
    pub fn key(self) -> &'static str {
        match self {
            Scope::Full => "full",
            Scope::WithoutReports => "without_reports",
            Scope::HeaderOnly => "header",
            Scope::InteractivePages => "interactive",
        }
    }

    pub fn parse(key: &str) -> Result<Scope, String> {
        Scope::ALL.into_iter().find(|s| s.key().eq_ignore_ascii_case(key.trim())).ok_or_else(|| tr_fmt!("Unknown copy scope {}: give full, without_reports, header or interactive", key))
    }

    pub fn title(self) -> &'static str {
        match self {
            Scope::Full => tr("Entire project"),
            Scope::WithoutReports => tr("Entire project without reports"),
            Scope::HeaderOnly => tr("Header data only"),
            Scope::InteractivePages => tr("Header data and interactive pages"),
        }
    }

    pub fn tip(self) -> &'static str {
        match self {
            Scope::Full => tr("Every page and all data of the project"),
            Scope::WithoutReports => tr("Every page but the report pages; the report blocks stay to generate them again"),
            Scope::HeaderOnly => tr("Project properties, settings, forms, symbols and parts; one empty page, no devices or cables"),
            Scope::InteractivePages => tr("The pages drawn by hand with their devices; no report pages, drilling patterns or model views"),
        }
    }

    /// Whether a copy of this scope keeps a page of kind `kind`.
    pub fn keeps(self, kind: PageKind) -> bool {
        match self {
            Scope::Full => true,
            Scope::WithoutReports => !matches!(kind, PageKind::Report(_)),
            Scope::HeaderOnly => false,
            Scope::InteractivePages => is_interactive(kind),
        }
    }
}

/// Pages drawn by hand: all but the report pages, drilling patterns and model views,
/// which the program draws from the project.
pub fn is_interactive(kind: PageKind) -> bool {
    !matches!(kind, PageKind::Report(_) | PageKind::Drilling(_) | PageKind::Model(_))
}

/// A copy of `prj` holding what `scope` takes. Every project has a page: a copy of the
/// header data has one empty page. A copy that leaves pages out is no subproject any
/// more: inserting it would remove the pages it left out from the main project.
pub fn copy(prj: &Project, scope: Scope) -> Project {
    if scope == Scope::HeaderOnly {
        return header(prj);
    }
    let mut out = prj.clone();
    out.pages.retain(|pg| scope.keeps(pg.kind));
    if scope != Scope::Full {
        out.subprojects.parent = None;
    }
    unlink(&mut out);
    if out.pages.is_empty() {
        out.normalize();
    }
    out
}

/// The header data of a project: its properties, settings and master data. Lists every
/// field, so a new one is a compile error here until it is placed.
fn header(prj: &Project) -> Project {
    let Project {
        format, info, pages: _, sections: _, parts, import_sources: _, devices: _, layout: _, cables: _, wire_numbering, potentials, wire_defaults, wire_colors, wire_settings,
        strips: _, plugs: _, plc_cards: _, plc: _, revisions: _, harnesses: _, symbols, forms, report_blocks, configuration, template, marking, fluid, pct_loops: _, languages,
        wiring_marks: _, mounting_marks: _, preplanning: _, structures, page_templates, layers, default_layers, plot_table, workflow, baselines: _, review: _, inspection: _,
        electrical, grid, property_db, accept_properties_from_macros, field: _, subprojects: _, model_options, xref, check_settings, integration, clients, names: _,
        stored_names: _, library_ids, property_rows, simulation: _, next_id, client, id_floor, symbol_cache: _, extra,
    } = prj;
    let mut out = Project {
        format: *format,
        info: info.clone(),
        pages: Vec::new(),
        parts: parts.clone(),
        wire_numbering: wire_numbering.clone(),
        potentials: potentials.clone(),
        wire_defaults: wire_defaults.clone(),
        wire_colors: *wire_colors,
        wire_settings: wire_settings.clone(),
        symbols: symbols.clone(),
        forms: forms.clone(),
        report_blocks: report_blocks.clone(),
        configuration: configuration.clone(),
        template: template.clone(),
        marking: marking.clone(),
        fluid: fluid.clone(),
        languages: languages.clone(),
        structures: structures.clone(),
        page_templates: page_templates.clone(),
        layers: layers.clone(),
        default_layers: default_layers.clone(),
        plot_table: plot_table.clone(),
        workflow: workflow.clone(),
        electrical: electrical.clone(),
        grid: grid.clone(),
        property_db: property_db.clone(),
        accept_properties_from_macros: *accept_properties_from_macros,
        model_options: model_options.clone(),
        xref: xref.clone(),
        check_settings: check_settings.clone(),
        integration: integration.clone(),
        clients: clients.clone(),
        library_ids: library_ids.clone(),
        // The values of the project's own properties; those of objects left out go with them.
        property_rows: property_rows.extract(|object| object == 0),
        next_id: *next_id,
        client: *client,
        id_floor: *id_floor,
        extra: extra.clone(),
        ..Project::default()
    };
    // Messages accepted for objects that are not copied.
    out.check_settings.accepted.clear();
    unlink(&mut out);
    out.normalize();
    out
}

/// A copy is another project: it keeps the PDM / ERP profiles and the links of the parts
/// (master data), but not the links of the project and its pages, the values of the last
/// export or the sync log, with which two projects would write the same records.
fn unlink(out: &mut Project) {
    let all = std::mem::take(&mut out.integration);
    out.integration.profiles = all.profiles;
    out.integration.items = all.items;
}

/// Where [`copy_into`] writes the copy of `src` named `base` in the folder `to`: a project
/// folder or split project in a folder of its own, a file beside the others.
pub fn target(src: &Path, to: &Path, base: &str) -> PathBuf {
    let ext = src.extension().and_then(|e| e.to_str()).unwrap_or("oec");
    let file = format!("{base}.{ext}");
    if crate::store::layout::is_manifest(src) || crate::store::is_split_index(src) {
        to.join(base).join(file)
    } else {
        to.join(file)
    }
}

/// Copies the project of the file, folder or archive `src` with `scope` into the folder
/// `to`, stored as the original is ([`write_copy`]). The project is only read: a session
/// of the process that has it open keeps the files it read ([`projects::peek_path`]).
pub fn copy_into(src: &Path, to: &Path, scope: Scope, name: Option<&str>, archive: &archive::ArchiveOptions, reports: &[archive::Report]) -> Result<PathBuf, String> {
    let (prj, _, _) = projects::peek_path(src)?;
    write_copy(copy(&prj, scope), src, to, name, &archive_of(src, archive), reports)
}

/// How the copy of the project stored at `src` is written if it is an archive: with the
/// comment and archive date of the original, and its PDF if the original has one and
/// `archive` a PDF writer (drawn again); an archive without a manifest is dated by
/// `archive`. Other files: `archive` as it is.
pub fn archive_of(src: &Path, archive: &archive::ArchiveOptions) -> archive::ArchiveOptions {
    let mut opts = archive.clone();
    let is_archive = src.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case(archive::ARCHIVE_EXT));
    let Some(bytes) = is_archive.then(|| std::fs::read(src).ok()).flatten().filter(|b| archive::is_archive(b)) else { return opts };
    let manifest = archive::manifest(&bytes).unwrap_or_default();
    opts.comment = manifest.comment;
    if !manifest.archived.is_empty() {
        opts.date = manifest.archived;
    }
    if !manifest.files.iter().any(|f| f == archive::PDF_FILE) {
        opts.pdf = None;
    }
    opts
}

/// Writes `copy`, a copy of the project stored at `src`, into the folder `to`, stored as
/// the original is ([`target`]). `name` renames the copy and its file (checked with
/// [`projects::check_name`]); without one it keeps the name of the project and the file
/// name of the original. An archive is written with `archive`. Nothing is written over
/// ([`projects::check_free`]). Returns where the copy went.
pub fn write_copy(mut copy: Project, src: &Path, to: &Path, name: Option<&str>, archive: &archive::ArchiveOptions, reports: &[archive::Report]) -> Result<PathBuf, String> {
    let base = match name {
        Some(name) => {
            projects::check_name(name)?;
            copy.info.name = name.trim().to_string();
            name.trim().to_string()
        }
        None => projects::file_stem(&src.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()),
    };
    let path = target(src, to, &base);
    projects::check_free(&path)?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| tr_fmt!("Cannot write {}: {}", dir.display(), openecraft_i18n::io_error(&e)))?;
    }
    projects::write_new(&path, &copy, archive, reports)?;
    Ok(path)
}

#[cfg(test)]
mod tests;
