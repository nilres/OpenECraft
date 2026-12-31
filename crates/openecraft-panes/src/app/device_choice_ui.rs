//! The dialog to choose the device a placed function belongs to (F23.5): the devices of the project that have
//! what the function needs, narrowed by a text and by a filter with its quick inputs.

use super::pane_views;
use super::properties_panel::steps::{self, Edits, PageRef, Step};
use super::quick_inputs_ui::QuickInputs;
use crate::session::Session;
use openecraft_api::Plugins;
use openecraft_core::forms::{ReportRoot, ViewDef};
use openecraft_core::model::Project;
use openecraft_core::index::DeviceEntry;
use openecraft_core::parts::PartsDb;
use openecraft_core::properties::{find_symbol, Object};
use openecraft_core::symbols::Func;
use openecraft_i18n::{tr, tr_fmt};
use openecraft_view::filter_schemes::FilterSchemes;
use openecraft_view::quick_inputs::with_typed;
use std::collections::{BTreeMap, HashMap, HashSet};

/// The filter the dialog lists by, the same for every function until another is chosen.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct DeviceFilter {
    chosen: Chosen,
    /// What is typed into its quick inputs, until the editor ends.
    #[serde(skip)]
    typed: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
enum Chosen {
    #[default]
    All,
    /// A scheme of the user.
    Scheme(String),
    /// A filtered view of the project.
    View(String),
}

/// A filter offered: its title and its expression.
struct Offer {
    filter: Chosen,
    title: String,
    expression: String,
}

fn offers(prj: &Project, schemes: &FilterSchemes) -> Vec<Offer> {
    let own = schemes.of(&ReportRoot::Device).map(|s| Offer { filter: Chosen::Scheme(s.name.clone()), title: s.name.clone(), expression: s.filter.clone() });
    let views = prj.forms.view_defs.iter().filter(|v| v.root == ReportRoot::Device && !v.filter.trim().is_empty());
    own.chain(views.map(|v| Offer { filter: Chosen::View(v.name.clone()), title: pane_views::title(v), expression: v.filter.clone() })).collect()
}

/// The devices a filter keeps, for a state of the project.
struct Kept {
    rev: u64,
    filter: String,
    tags: Result<HashSet<String>, String>,
}

/// The dialog for the placed function `id`.
pub struct DeviceChoice {
    id: u64,
    /// The tag when the dialog opened: another one since then closes it.
    old: String,
    search: String,
    quick: QuickInputs,
    kept: Option<Kept>,
    /// Why the last choice was refused.
    pub error: Option<String>,
}

/// Whether a device has what a function `func` belongs to: a main function for a contact, for example.
fn fits(func: Func, dev: &DeviceEntry) -> bool {
    match func {
        Func::Aux(_) => !dev.mains.is_empty(),
        Func::Terminal | Func::Plc | Func::Plug(_) => !dev.others.is_empty(),
        _ => true,
    }
}

fn kept(session: &Session, plugins: &Plugins, def: &ViewDef) -> Result<HashSet<String>, String> {
    let checks: HashMap<String, String> = plugins.checks().map(|c| (c.name.clone(), openecraft_api::params::text(&c.title).to_string())).collect();
    let found = openecraft_view::rows_with(&session.prj, &session.index, Some(&session.analysis), &checks, None, def)?;
    match found.error {
        Some(e) => Err(e),
        None => Ok(found.rows.into_iter().filter_map(|r| if let Object::Device(tag) = r.object { Some(tag) } else { None }).collect()),
    }
}

impl DeviceChoice {
    /// None for a symbol that is not there.
    pub fn new(prj: &Project, id: u64) -> Option<DeviceChoice> {
        let (_, s) = find_symbol(prj, id)?;
        Some(DeviceChoice { id, old: s.tag.clone(), search: String::new(), quick: QuickInputs::default(), kept: None, error: None })
    }

    /// Whether the function still has the tag the dialog opened with.
    pub fn is_current(&self, prj: &Project) -> bool {
        find_symbol(prj, self.id).is_some_and(|(_, s)| s.tag == self.old)
    }

    /// Draws the dialog; gives the device chosen.
    pub fn ui(&mut self, ui: &mut egui::Ui, session: &Session, plugins: &Plugins, schemes: &FilterSchemes, filter: &mut DeviceFilter) -> Option<String> {
        let prj = &session.prj;
        ui.add(egui::TextEdit::singleline(&mut self.search).hint_text(tr("Search device tags")).desired_width(f32::INFINITY));
        let expression = filter_ui(ui, prj, schemes, filter);
        let mut def = ViewDef { name: "device_choice".into(), root: ReportRoot::Device, filter: with_typed(&expression, &filter.typed), ..Default::default() };
        if let Some((name, value)) = self.quick.boxes(ui, session, plugins, &def) {
            filter.typed.insert(name, value);
            def.filter = with_typed(&expression, &filter.typed);
        }
        let rev = session.history.rev;
        if def.filter.trim().is_empty() {
            self.kept = None;
        } else if self.kept.as_ref().is_none_or(|k| k.rev != rev || k.filter != def.filter) {
            self.kept = Some(Kept { rev, tags: kept(session, plugins, &def), filter: def.filter });
        }
        ui.separator();
        let chosen = self.list(ui, session);
        if let Some(e) = &self.error {
            ui.colored_label(crate::style::error(), e);
        }
        chosen
    }

    fn list(&self, ui: &mut egui::Ui, session: &Session) -> Option<String> {
        let prj = &session.prj;
        let kept = match self.kept.as_ref().map(|k| &k.tags) {
            Some(Err(e)) => {
                ui.colored_label(crate::style::error(), e);
                return None;
            }
            Some(Ok(tags)) => Some(tags),
            None => None,
        };
        let (_, s) = find_symbol(prj, self.id)?;
        let func = s.func(&*prj.symbol(&s.sym)?);
        let search = self.search.trim().to_lowercase();
        let mut all = 0;
        let mut shown: Vec<(&str, String)> = Vec::new();
        for tag in session.index.sorted_tags().into_iter().filter(|t| fits(func, &session.index.devices[*t])) {
            all += 1;
            let text = prj.structures.notation.show(tag);
            if kept.is_none_or(|k| k.contains(tag.as_str())) && (search.is_empty() || text.to_lowercase().contains(&search)) {
                shown.push((tag, text.to_string()));
            }
        }
        ui.weak(tr_fmt!("{} of {} devices this function can belong to", shown.len(), all));
        let mut chosen = None;
        let height = ui.spacing().interact_size.y;
        egui::ScrollArea::vertical().max_height(360.0).auto_shrink([false, true]).show_rows(ui, height, shown.len(), |ui, rows| {
            for (tag, text) in &shown[rows] {
                if ui.selectable_label(*tag == s.tag, text).clicked() {
                    chosen = Some(tag.to_string());
                }
            }
        });
        chosen
    }

    /// Moves the function to the device `tag`, one undo step; nothing for the device it has.
    pub fn apply(&self, session: &mut Session, plugins: &Plugins, parts_db: &PartsDb, tag: &str) -> Result<(), String> {
        let (page, _) = find_symbol(&session.prj, self.id).ok_or_else(|| steps::changed().to_string())?;
        if tag == self.old {
            return Ok(());
        }
        let step = Step::MoveToDevice { page: PageRef::of(&session.prj, page), symbol: self.id, tag: tag.into() };
        steps::apply(session, plugins, parts_db, Edits { steps: vec![step], ..Default::default() }).errors.into_iter().next().map_or(Ok(()), Err)
    }
}

/// The choice of the filter; gives the expression of the one chosen, empty for all devices. One that is no longer
/// there lists all.
fn filter_ui(ui: &mut egui::Ui, prj: &Project, schemes: &FilterSchemes, filter: &mut DeviceFilter) -> String {
    let offers = offers(prj, schemes);
    let at = |f: &DeviceFilter| offers.iter().find(|o| o.filter == f.chosen);
    ui.horizontal(|ui| {
        ui.label(tr("Filter"));
        let list = egui::ComboBox::from_id_salt("device_filter").width(200.0).selected_text(at(filter).map_or(tr("All devices"), |o| &o.title)).show_ui(ui, |ui| {
            let mut chosen = None;
            if ui.selectable_label(at(filter).is_none(), tr("All devices")).clicked() {
                chosen = Some(Chosen::All);
            }
            for o in &offers {
                if ui.selectable_label(o.filter == filter.chosen, &o.title).clicked() {
                    chosen = Some(o.filter.clone());
                }
            }
            if let Some(chosen) = chosen.filter(|c| *c != filter.chosen) {
                *filter = DeviceFilter { chosen, typed: BTreeMap::new() };
            }
        });
        list.response.on_hover_text(tr("Your filter schemes for devices and the filtered device views of the project; Choose view › Filter… of the devices navigator makes them"));
    });
    at(filter).map(|o| o.expression.clone()).unwrap_or_default()
}

#[cfg(test)]
mod tests;
