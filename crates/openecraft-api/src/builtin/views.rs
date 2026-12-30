//! Views: the shipped navigators and lists of objects and the commands that keep those of a
//! project. Listing and running them needs all plugins: `list_views` and `run_view` of
//! [`crate::output`].

use super::{add_ctx_commands, info, CtxSpec};
use crate::params::{optional, param, Args, Kind};
use crate::{Ctx, Info, Plugin, Registry};
use openecraft_core::forms::ViewDef;
use openecraft_core::index::Index;
use openecraft_i18n::{tr, tr_const, tr_fmt};
use openecraft_view::criteria::Criteria;
use serde_json::{json, Value};

pub struct ProjectViews;

impl Plugin for ProjectViews {
    fn info(&self) -> Info {
        info("project_views", tr_const!("Project views"), tr_const!("Navigators and lists of objects as definitions"))
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        reg.views.extend(openecraft_view::shipped());
        add_ctx_commands(reg, CTX_COMMANDS)
    }
}

pub static CTX_COMMANDS: &[CtxSpec] = &[
    CtxSpec {
        name: "define_view",
        help: tr_const!("Stores a view definition in the project: a navigator or list of objects, listed by list_views; a definition of the same name is replaced"),
        params: &[param("definition", Kind::Str, tr_const!("The definition as JSON with its name (snake_case) and title: root (device, page, cable, wire_unit, issue, comment, plc_point, strip_terminal, plug_contact, plug_side, unplaced), filter, levels (by: structure, type, page_tree, section, panel_layout or {\"format\": \"…\"}), leaf (the title of an object as a format), sorts (format, descending), columns (header, format, width) and inputs (name, label, of: the formats searched)"))],
        run: define_view,
    },
    CtxSpec {
        name: "set_view_filter",
        help: tr_const!("Filters a view by lines of property, operator and value, or by an expression, and stores it in the project; a built-in view is stored as a copy under a name of its own"),
        params: &[
            param("name", Kind::Str, tr_const!("Name of the view (list_views)")),
            optional("save_as", Kind::Str, tr_const!("Name the filtered view gets (snake_case); required for a built-in view, default: the view itself")),
            optional("title", Kind::Str, tr_const!("Title of the filtered view")),
            optional("criteria", Kind::List, tr_const!("The lines: objects with property (e.g. device.location), language (a language code of the project; default: the text as entered), operator (contains, is with * and ? and alternatives separated by semicolons, less, greater or empty), value, not, quick (the pane shows a box to type the value into, run_view takes it in inputs; without a value the line waits) and off (kept without effect); an object with criteria (further lines), any and off is a bracket")),
            optional("any", Kind::Bool, tr_const!("One line is enough (default: all of them have to hold)")),
            optional("scheme", Kind::Str, tr_const!("The text of a file with one filter scheme (view_filter_scheme) instead of criteria")).no_file(),
            optional("filter", Kind::Str, tr_const!("The filter as an expression of the format language instead of criteria; empty: everything is listed")),
        ],
        run: set_view_filter,
    },
    CtxSpec {
        name: "delete_view",
        help: tr_const!("Deletes a view definition of the project"),
        params: &[param("name", Kind::Str, tr_const!("Name of the view definition"))],
        run: delete_view,
    },
];

/// The definition in the JSON text of a parameter.
pub(crate) fn definition(json: &str) -> Result<ViewDef, String> {
    serde_json::from_str(json).map_err(|e| tr_fmt!("Invalid view definition: {}", e))
}

/// Stores a definition after running it once, so that one no view can show is refused before it
/// is kept. A format that fails at an object is named in the answer: it depends on the data of
/// the moment.
fn define_view(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    store(ctx, definition(a.req("definition"))?)
}

fn set_view_filter(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let scheme = match a.str("scheme").map(openecraft_view::filter_schemes::read).transpose()?.map(<[_; 1]>::try_from) {
        Some(Ok([one])) => Some(one),
        Some(Err(_)) => return Err(tr("The file has several filter schemes: give one").into()),
        None => None,
    };
    let filter = match (a.str("filter"), a.value("criteria").filter(|v| !v.is_null())) {
        (None, None) if scheme.is_some() => scheme.as_ref().map(|s| s.filter.clone()).unwrap_or_default(),
        (Some(_), Some(_)) => return Err(tr_fmt!("Give only one of {}", "filter, criteria")),
        _ if scheme.is_some() => return Err(tr_fmt!("Give only one of {}", "filter, criteria, scheme")),
        (Some(f), None) => f.trim().to_string(),
        (None, Some(lines)) => {
            let lines = serde_json::from_value(lines.clone()).map_err(|e| tr_fmt!("Invalid criteria: {}", e))?;
            let criteria = Criteria { lines, any: a.flag("any"), off: false };
            if let Some(code) = criteria.languages().into_iter().find(|l| !has_language(ctx.project(), l)) {
                return Err(no_language(code));
            }
            criteria.expression()
        }
        (None, None) => return Err(tr_fmt!("Missing parameter: {}", "criteria")),
    };
    let name = a.req("name").trim();
    let prj = ctx.project();
    let own = prj.forms.view_defs.iter().find(|d| d.name == name).cloned();
    let mut def = own.or_else(|| openecraft_view::shipped().into_iter().find(|d| d.name == name)).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No view definition named {}", name)))?;
    if let Some(s) = scheme.filter(|s| s.root != def.root) {
        return Err(tr_fmt!("The filter scheme {} is for another kind of object: {}", s.name, s.root.title()));
    }
    if let Some(new) = a.str("save_as").map(str::trim).filter(|n| !n.is_empty()) {
        def.name = new.into();
    }
    if let Some(title) = a.str("title").map(str::trim).filter(|t| !t.is_empty()) {
        def.title = title.to_string().into();
    }
    def.filter.clone_from(&filter);
    let mut stored = store(ctx, def)?;
    stored["filter"] = filter.into();
    Ok(stored)
}

/// Whether the texts of the project are in this language or translated into it.
pub(crate) fn has_language(prj: &openecraft_core::model::Project, code: &str) -> bool {
    prj.languages.all().iter().any(|l| l == code)
}

pub(crate) fn no_language(code: &str) -> String {
    crate::coded(crate::ErrorKind::NotFound, tr_fmt!("{} is no language of the project", code))
}

fn store(ctx: &mut Ctx, def: ViewDef) -> Result<Value, String> {
    if !crate::is_snake_case(&def.name) {
        return Err(tr_fmt!("The name of a view definition must be snake_case: {}", def.name));
    }
    if openecraft_view::shipped().iter().any(|v| v.name == def.name) {
        return Err(tr_fmt!("{} is the name of a built-in view", def.name));
    }
    let prj = ctx.project();
    if def.working_section || openecraft_core::working_sections::find(prj, &def.name).is_ok() {
        return Err(tr_fmt!("{} is a working section: define_working_section changes it", def.name));
    }
    let an = openecraft_view::needs_analysis(&def).then(|| openecraft_core::analysis::Analysis::build(prj));
    let error = openecraft_view::rows_in(prj, &Index::build(prj), an.as_ref(), &def)?.error;
    ctx.edit(|prj| {
        let defs = &mut prj.forms.view_defs;
        match defs.iter_mut().find(|d| d.name == def.name) {
            Some(d) => *d = def.clone(),
            None => defs.push(def.clone()),
        }
        Ok(json!({ "name": def.name, "definitions": defs.len(), "error": error }))
    })
}

fn delete_view(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let name = a.req("name");
        let i = prj.forms.view_defs.iter().position(|d| d.name == name && !d.working_section).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No view definition named {}", name)))?;
        prj.forms.view_defs.remove(i);
        Ok(json!({ "removed": name }))
    })
}

#[cfg(test)]
mod tests;
