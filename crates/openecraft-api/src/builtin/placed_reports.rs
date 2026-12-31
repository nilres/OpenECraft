//! Report tables placed on drawing pages (`PlacedReport`): commands that place and change them. Moving, copying and
//! deleting them is that of the texts they are.

use super::common::{editable, report_named, PAGE};
use super::drawing::{num, on_page};
use crate::params::{optional, param, Args, Kind, Param};
use crate::{Ctx, Registry, ReportList};
use openecraft_core::model::{Project, ReportId, TextItem};
use openecraft_core::report_blocks::PlacedReport;
use openecraft_i18n::{tr, tr_const, tr_fmt};
use serde_json::{json, Value};

/// Adds the commands; `current` gives the reports of the host.
pub(super) fn register(reg: &mut Registry, current: impl Fn() -> ReportList + Clone + Send + Sync + 'static) {
    let settings = [TABLE_SCHEME, TABLE_GROUPS, TABLE_THIS_PAGE, TABLE_ROWS, TABLE_TITLE, TABLE_WIDTH, TABLE_SIZE];
    let list = current.clone();
    let mut params = vec![
        PAGE,
        param("x", Kind::Num, tr_const!("X position in mm")),
        param("y", Kind::Num, tr_const!("Y position in mm (downwards)")),
        param("report", Kind::Str, tr_const!("Report name from list_reports")),
    ];
    params.extend(settings.clone());
    reg.command_ctx("add_report_table", tr_const!("Places the table of a report on a drawing page; it follows the project"), params, move |c, a| add_report_table(c, a, &list()));
    let mut params = vec![
        PAGE,
        param("id", Kind::Int, tr_const!("Id of the report table")),
        optional("x", Kind::Num, tr_const!("X position in mm")),
        optional("y", Kind::Num, tr_const!("Y position in mm (downwards)")),
        optional("report", Kind::Str, tr_const!("Report name from list_reports")),
    ];
    params.extend(settings);
    reg.command_ctx("update_report_table", tr_const!("Changes a report table placed on a page (only the given properties)"), params, move |c, a| update_report_table(c, a, &current()));
}

fn report_of(prj: &Project, name: &str, list: &ReportList) -> Result<ReportId, String> {
    report_named(&list.of(prj), name).map(|r| ReportId::new(&r.name))
}

const TABLE_SCHEME: Param = optional("scheme", Kind::Str, tr_const!("Report scheme; empty: the standard form of the report"));
const TABLE_GROUPS: Param = optional("groups", Kind::Str, tr_const!("Only the groups matching these patterns, e.g. -X* (separated by commas); empty: all"));
const TABLE_THIS_PAGE: Param = optional("this_page", Kind::Bool, tr_const!("Only the rows that lead to an item of this page"));
const TABLE_ROWS: Param = optional("rows", Kind::Int, tr_const!("Room for so many rows; more of them are counted below the table"));
const TABLE_TITLE: Param = optional("title", Kind::Str, tr_const!("Title; empty: the title of the report"));
const TABLE_WIDTH: Param = optional("width", Kind::Num, tr_const!("Width of the table in mm (default 180)"));
const TABLE_SIZE: Param = optional("size", Kind::Num, tr_const!("Text height of the rows in mm (default 2.2)"));

fn report_table_json(t: &TextItem) -> Value {
    let table = t.table.as_deref().cloned().unwrap_or_default();
    let (width, height) = table.extent(t);
    json!({
        "id": t.id, "x": t.pos.x, "y": t.pos.y, "report": table.report.as_str(), "scheme": table.scheme, "groups": table.groups,
        "this_page": table.this_page, "rows": table.rows, "title": t.text, "width": width, "height": height, "size": t.size
    })
}

/// Takes the parameters of `add_report_table` / `update_report_table` that are given; `report`: that of `report`.
fn report_table_args(prj: &Project, t: &mut TextItem, a: &Args, report: Option<ReportId>) -> Result<(), String> {
    let mut table = t.table.as_deref().cloned().unwrap_or_default();
    if let Some(report) = report.filter(|r| *r != table.report) {
        table.report = report;
        table.scheme.clear();
    }
    if let Some(s) = a.str("scheme") {
        let s = s.trim();
        if !s.is_empty() && !openecraft_core::forms::scheme_names(prj, table.report).iter().any(|n| n == s) {
            return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown report scheme: {}", s)));
        }
        table.scheme = s.to_string();
    }
    if let Some(g) = a.str("groups") {
        table.groups = g.trim().to_string();
    }
    if a.value("this_page").is_some() {
        table.this_page = a.flag("this_page");
    }
    if let Some(n) = a.int("rows") {
        let most = PlacedReport::MAX_ROWS;
        table.rows = usize::try_from(n).ok().filter(|n| (1..=most).contains(n)).ok_or_else(|| crate::coded(crate::ErrorKind::OutOfRange, tr_fmt!("The table takes 1 to {} rows", most)))?;
    }
    if let Some(title) = a.str("title") {
        t.text = title.trim().to_string();
    }
    if let Some(w) = a.num("width") {
        if !(20.0..=1000.0).contains(&w) {
            return Err(crate::coded(crate::ErrorKind::OutOfRange, tr("The width of the table must be from 20 to 1000 mm").to_string()));
        }
        t.width = w;
    }
    if let Some(s) = a.num("size") {
        if !(1.0..=10.0).contains(&s) {
            return Err(crate::coded(crate::ErrorKind::OutOfRange, tr("The text height of the table must be from 1 to 10 mm").to_string()));
        }
        t.size = s;
    }
    t.table = Some(Box::new(table));
    Ok(())
}

fn add_report_table(c: &mut Ctx, a: &Args, list: &ReportList) -> Result<Value, String> {
    let report = report_of(c.project(), a.req("report"), list)?;
    c.edit(|prj| {
        let i = editable(prj, a.req("page"))?;
        let pos = on_page(prj, i, num(a, "x").unwrap_or_default(), num(a, "y").unwrap_or_default())?;
        let id = prj.new_id();
        let layer = openecraft_core::graphics::new_item_layer(prj, "", openecraft_core::graphics::GraphicKind::Text);
        let mut t = TextItem { id, pos, size: 2.2, layer, ..Default::default() };
        report_table_args(prj, &mut t, a, Some(report))?;
        let out = report_table_json(&t);
        prj.pages[i].texts.push(t);
        Ok(out)
    })
}

fn update_report_table(c: &mut Ctx, a: &Args, list: &ReportList) -> Result<Value, String> {
    let report = a.str("report").map(|r| report_of(c.project(), r, list)).transpose()?;
    c.edit(|prj| {
        let i = editable(prj, a.req("page"))?;
        let id = a.int("id").unwrap_or_default() as u64;
        let at = prj.pages[i].texts.iter().position(|t| t.id == id && t.table.is_some()).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No report table with id {}", id)))?;
        let mut t = prj.pages[i].texts[at].clone();
        if num(a, "x").is_some() || num(a, "y").is_some() {
            t.pos = on_page(prj, i, num(a, "x").unwrap_or(t.pos.x.into()), num(a, "y").unwrap_or(t.pos.y.into()))?;
        }
        report_table_args(prj, &mut t, a, report)?;
        let out = report_table_json(&t);
        prj.pages[i].texts[at] = t;
        Ok(out)
    })
}

#[cfg(test)]
mod tests;
