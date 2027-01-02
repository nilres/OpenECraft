//! The page types where one is chosen: the page properties, the New page menu and the page templates. In alphabetical
//! order of the language shown, each with its mark (interactive or automatic) and what it does as a tooltip; the types
//! of the project stand among the built-in ones.

use egui::{Button, ComboBox, Response, RichText};
use openecraft_core::model::page_types::{self, cmp_titles, PageType};
use openecraft_core::model::{Page, PageKind, Project, ReportId};
use openecraft_core::page_templates::{self, PageTemplate};
use openecraft_i18n::{tr, tr_fmt};

/// An entry to choose a type: the name shown, the page kind it gives and the type.
#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub label: String,
    pub kind: PageKind,
    pub page_type: PageType,
}

/// The name of the type and its mark, e.g. `Schematic – interactive`.
pub fn marked(name: &str, t: &PageType) -> String {
    format!("{name} – {}", t.origin.title())
}

/// A row of a list of types.
pub fn type_row(ui: &mut egui::Ui, selected: bool, label: &str, t: &PageType) -> Response {
    ui.add(Button::selectable(selected, label).right_text(RichText::new(t.origin.title()).weak())).on_hover_text(t.hint())
}

/// A built-in type with its own name.
fn built_in(t: &PageType) -> bool {
    t.base.is_empty() && page_types::builtin(&t.key).is_some_and(|b| b.title() == t.title())
}

/// The types `page` can be given: the built-in ones with the page kinds they stand for (one per report and enclosure)
/// and the project's types based on the type of its kind.
pub fn page_choices(prj: &Project, page: &Page, reports: &[(ReportId, String)]) -> Vec<Choice> {
    let mut out = Vec::new();
    for t in prj.all_page_types() {
        let mut add = |kind: PageKind, label: String| out.push(Choice { label, kind, page_type: t.clone() });
        let enclosures = prj.layout.enclosures.iter();
        match t.key.as_str() {
            "schematic" => add(PageKind::Schematic, t.title()),
            "cover" => add(PageKind::Cover, t.title()),
            "overview" => add(PageKind::Overview, t.title()),
            "graphic" => add(PageKind::Graphic, t.title()),
            "document" => add(PageKind::Document, t.title()),
            "report" => reports.iter().for_each(|(id, title)| add(PageKind::Report(*id), tr_fmt!("Report: {}", title))),
            "mounting" => enclosures.for_each(|e| add(PageKind::Mounting(e.id), tr_fmt!("Mounting layout {}", e.name))),
            "drilling" => enclosures.for_each(|e| add(PageKind::Drilling(e.id), tr_fmt!("Drilling pattern {}", e.name))),
            "model_view" => enclosures.for_each(|e| add(PageKind::Model(e.id), tr_fmt!("Model view {}", e.name))),
            // One entry; the level is chosen with the other options of the plan.
            "installation_plan" => {
                let first = prj.layout.buildings.iter().flat_map(|b| &b.levels).next().map(|l| PageKind::InstallationPlan(l.id));
                if let Some(kind) = Some(page.kind).filter(|k| matches!(k, PageKind::InstallationPlan(_))).or(first) {
                    add(kind, t.title());
                }
            }
            _ if t.base_key() == page_types::key_of(page.kind) => add(page.kind, t.title()),
            _ => {}
        }
    }
    out.sort_by(|a, b| cmp_titles(&a.label, &b.label));
    out
}

/// The type of `page` as a list to choose from; the page kind and the type chosen.
pub fn page_type_combo(ui: &mut egui::Ui, prj: &Project, page: &Page, reports: &[(ReportId, String)]) -> Option<(PageKind, String)> {
    let now = prj.page_type(page);
    let choices = page_choices(prj, page, reports);
    let is_now = |c: &Choice| c.kind == page.kind && c.page_type.key == now.key;
    let shown = choices.iter().find(|c| is_now(c)).map_or_else(|| now.title(), |c| c.label.clone());
    let mut chosen = None;
    ComboBox::from_id_salt("pgkind")
        .selected_text(shown)
        .show_ui(ui, |ui| {
            for c in &choices {
                if type_row(ui, is_now(c), &c.label, &c.page_type).clicked() && !is_now(c) {
                    chosen = Some((c.kind, c.page_type.key.clone()));
                }
            }
        })
        .response
        .on_hover_text(now.hint());
    chosen
}

/// The types with their entries in the New page menu.
pub fn new_page_types(prj: &Project) -> Vec<(String, PageType)> {
    let label = |t: &PageType| match t.key.as_str() {
        _ if !built_in(t) => tr_fmt!("New page of type {}", t.title()),
        "schematic" => tr("New schematic page").to_string(),
        "cover" => tr("New cover sheet").to_string(),
        "overview" => tr("New overview page").to_string(),
        "graphic" => tr("New graphics page").to_string(),
        "document" => tr("New document page…").to_string(),
        "report" => tr("New report page").to_string(),
        "mounting" => tr("New mounting layout page").to_string(),
        "drilling" => tr("New drilling pattern page").to_string(),
        "model_view" => tr("New model view page").to_string(),
        _ => tr("New installation plan page").to_string(),
    };
    let mut out: Vec<(String, PageType)> = prj.all_page_types().into_iter().map(|t| (label(&t), t)).collect();
    out.sort_by(|a, b| cmp_titles(&a.0, &b.0));
    out
}

/// The type of the pages made from a template.
pub fn template_type(prj: &Project, t: &PageTemplate) -> PageType {
    prj.page_type_of(t.kind, &t.type_key).into_owned()
}

/// The type `of` of a template of kind `kind` with its mark; a built-in one named as the page kind.
pub fn template_type_label(kind: PageKind, of: &PageType) -> String {
    marked(&if built_in(of) { kind.label() } else { of.title() }, of)
}

/// The page templates by their type.
pub fn templates_by_type(prj: &Project) -> Vec<(PageType, Vec<PageTemplate>)> {
    let mut out: Vec<(PageType, Vec<PageTemplate>)> = Vec::new();
    for t in page_templates::all(prj) {
        let of = template_type(prj, &t);
        match out.iter_mut().find(|(x, _)| x.key == of.key) {
            Some((_, list)) => list.push(t),
            None => out.push((of, vec![t])),
        }
    }
    out.sort_by(|a, b| cmp_titles(&a.0.title(), &b.0.title()));
    out
}

/// The types the project's template `t` can take, as a list to choose from while there is more than one; the key of the
/// type chosen.
pub fn template_type_cell(ui: &mut egui::Ui, prj: &Project, t: &PageTemplate, now: &PageType, label: &str) -> Option<String> {
    let mut types = prj.page_types_for(t.kind);
    if types.len() < 2 {
        ui.add(egui::Label::new(label).truncate()).on_hover_text(now.hint());
        return None;
    }
    types.sort_by(|a, b| cmp_titles(&a.title(), &b.title()));
    let mut chosen = None;
    ComboBox::from_id_salt(("template_type", &t.name))
        .selected_text(label)
        .width(ui.available_width())
        .truncate()
        .show_ui(ui, |ui| {
            for x in &types {
                if type_row(ui, x.key == now.key, &x.title(), x).clicked() && x.key != now.key {
                    chosen = Some(x.key.clone());
                }
            }
        })
        .response
        .on_hover_text(now.hint());
    chosen
}

#[cfg(test)]
mod tests;
