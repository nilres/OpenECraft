//! The files the links of the project name (roadmap 3.23), read from the disk into the project and written out again.

use super::{optional, param, Args, Kind, Tool};
use crate::session::Session;
use openecraft_api::{coded, ErrorKind};
use openecraft_core::collected_files::{self as files, Found, State};
use openecraft_core::store::{is_split_index, layout};
use openecraft_i18n::{tr, tr_const, tr_fmt};
use serde_json::{json, Value};
use std::path::Path;

pub static TOOLS: &[Tool] = &[
    Tool {
        name: "collect_referenced_files",
        help: tr_const!("Takes the files that links of texts, properties and parts name by a path into the project, so that archives, backups and copies hold them, and changes the links. Only lists them with their size unless dry_run is false. A file outside the project folder, on another computer or larger than 20 MB is only taken when files names it"),
        params: &[
            optional("dry_run", Kind::Bool, tr_const!("Only list the files (default: true)")),
            optional("files", Kind::Str, tr_const!("Files to take as well, separated by semicolons: the path or link as the list gives it")),
            optional(openecraft_api::START_REVISION, Kind::Bool, tr_const!("Starts the next revision when the change would edit released pages: they are unlocked and the revision keeps what they look like now")),
        ],
        needs_project: true,
        run: collect_referenced_files,
    },
    Tool {
        name: "export_collected_file",
        help: tr_const!("Writes a file collected into the project to the disk"),
        params: &[param("name", Kind::Str, tr_const!("Name of the collected file, or a link to it (document:…)")).no_file(), param("path", Kind::Str, tr_const!("Output file, which must not exist yet"))],
        needs_project: true,
        run: export_collected_file,
    },
];

fn shown(f: &Found) -> Value {
    json!({ "link": f.link, "path": f.path, "state": f.state, "bytes": f.size, "places": f.places })
}

fn collect_referenced_files(s: &mut Session, a: &Args) -> Result<Value, String> {
    let project = s.path.clone();
    let own = project.as_deref().is_some_and(|p| layout::is_manifest(p) || is_split_index(p));
    let within = |path: &Path| s.may_use(path).is_ok();
    let found = files::scan(s.project()?, project.as_deref(), own, s.mcp_limits().is_some().then_some(&within));
    let named: Vec<&str> = a.str("files").unwrap_or_default().split(';').map(str::trim).filter(|n| !n.is_empty()).collect();
    let chosen = files::choose(&found, &named).map_err(|e| if found.iter().any(|f| f.state == State::Refused) { coded(ErrorKind::Refused, e) } else { e })?;
    let left: Vec<Value> = found
        .iter()
        .filter(|f| !chosen.contains(f))
        .map(|f| {
            let mut v = shown(f);
            v["reason"] = json!(files::reason(f));
            v
        })
        .collect();
    if a.value("dry_run").and_then(Value::as_bool).unwrap_or(true) {
        return Ok(json!({ "dry_run": true, "files": chosen.into_iter().map(shown).collect::<Vec<_>>(), "left_out": left }));
    }
    // A file that cannot be read is named and keeps its link; the others are taken.
    let (mut contents, mut failed) = (Vec::new(), Vec::new());
    for f in chosen {
        match files::read(f, u64::MAX) {
            Ok(d) => contents.push(json!({ "link": f.link, "name": d.name, "data": d.data.as_str() })),
            Err(e) => failed.push(json!({ "link": f.link, "path": f.path, "error": e })),
        }
    }
    let done = if contents.is_empty() {
        json!([])
    } else {
        let command = s.plugins.command("embed_referenced_files").cloned().ok_or_else(|| tr("The plugin Project management is switched off").to_string())?;
        let start = a.flag(openecraft_api::START_REVISION);
        s.run_command(&command, json!({ "contents": contents, "start_revision": start }).as_object().unwrap_or(&serde_json::Map::new()))?["collected"].take()
    };
    Ok(json!({ "dry_run": false, "collected": done, "failed": failed, "left_out": left }))
}

fn export_collected_file(s: &mut Session, a: &Args) -> Result<Value, String> {
    let (prj, name) = (s.project()?, a.req("name").trim());
    let doc = files::resolve(prj, name).or_else(|| prj.collected_files.iter().find(|d| d.name == name));
    let doc = doc.ok_or_else(|| coded(ErrorKind::NotFound, tr_fmt!("The project has no collected file {}", name)))?;
    let (bytes, path) = (doc.bytes()?, a.req("path"));
    let write = || std::io::Write::write_all(&mut std::fs::OpenOptions::new().write(true).create_new(true).open(path)?, &bytes);
    write().map_err(|e| tr_fmt!("Cannot write {}: {}", path, openecraft_i18n::io_error(&e)))?;
    Ok(json!({ "path": path, "name": doc.name, "bytes": bytes.len() }))
}

#[cfg(test)]
mod tests;
