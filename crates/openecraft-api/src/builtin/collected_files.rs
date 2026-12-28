//! The files the links of the project name (roadmap 3.23): listed, taken into the project by their content and
//! dropped again. Commands of the plugin `management`. The files are read by the tool `collect_referenced_files` of
//! the command line and by the editor: a command sees no disk.

use super::CtxSpec;
use crate::params::{param, Args, Kind};
use crate::{coded, Ctx, ErrorKind};
use openecraft_core::collected_files as files;
use openecraft_core::document::Document;
use openecraft_core::model::Project;
use openecraft_i18n::{tr, tr_const};
use serde_json::{json, Value};

pub static CTX_COMMANDS: &[CtxSpec] = &[
    CtxSpec {
        name: "list_referenced_files",
        help: tr_const!("Lists the links of texts, properties and parts that name a file by a path, and the files collected into the project with their size and the links to them"),
        params: &[],
        run: |c, _| Ok(list(c.project())),
    },
    CtxSpec {
        name: "embed_referenced_files",
        help: tr_const!("Takes files given by their content into the project and changes the links that name them (the tool collect_referenced_files reads them from the disk)"),
        params: &[param("contents", Kind::List, tr_const!("The files: objects with the link as list_referenced_files gives it, the file name and the content in base64 (data)"))],
        run: embed_referenced_files,
    },
    CtxSpec {
        name: "remove_collected_file",
        help: tr_const!("Drops a file collected into the project that no link names any more"),
        params: &[param("name", Kind::Str, tr_const!("Name of the collected file")).no_file()],
        run: remove_collected_file,
    },
];

fn list(prj: &Project) -> Value {
    let links: Vec<Value> = files::links(prj).into_iter().map(|(link, places)| json!({ "link": link, "places": places })).collect();
    let collected: Vec<Value> = prj.collected_files.iter().map(|d| json!({ "name": d.name, "link": format!("{}{}", files::SCHEME, d.name), "bytes": d.size(), "places": files::uses(prj, &d.name) })).collect();
    json!({ "links": links, "collected": collected })
}

fn embed_referenced_files(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let given = a.value("contents").and_then(Value::as_array).ok_or_else(|| tr("contents must be a list of objects with link, name and data").to_string())?;
    let file = |v: &Value| {
        let text = |key: &str| v.get(key).and_then(Value::as_str).map(str::to_string);
        Some((text("link")?, Document { name: text("name")?, data: text("data")?.into() }))
    };
    let list: Vec<(String, Document)> = given.iter().map(file).collect::<Option<_>>().ok_or_else(|| tr("contents must be a list of objects with link, name and data").to_string())?;
    for (_, file) in &list {
        file.bytes()?;
    }
    let done = ctx.edit(|prj| files::embed(prj, list))?;
    Ok(json!({ "collected": done.iter().map(|e| json!({ "link": e.link, "name": e.name, "new_link": format!("{}{}", files::SCHEME, e.name) })).collect::<Vec<_>>() }))
}

fn remove_collected_file(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let name = a.req("name");
    if !ctx.project().collected_files.iter().any(|d| d.name == name) {
        return Err(coded(ErrorKind::NotFound, openecraft_i18n::tr_fmt!("The project has no collected file {}", name)));
    }
    ctx.edit(|prj| files::remove(prj, name))?;
    Ok(json!({ "removed": name }))
}

#[cfg(test)]
mod tests;
