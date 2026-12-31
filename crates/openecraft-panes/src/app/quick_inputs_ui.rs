//! The quick inputs of a navigator (F23.5): a box above its list for the value of each line of its filter
//! marked so. What is typed is the user's ([`PaneViews::type_into`]); the view of the project stays as it is.

use super::pane_views::PaneViews;
use super::view_filter_ui::{values_menu, Of, Values};
use crate::session::Session;
use openecraft_api::Plugins;
use openecraft_core::forms::{ReportRoot, ViewDef};
use openecraft_core::model::Project;
use openecraft_core::properties;
use openecraft_i18n::tr;
use openecraft_view::criteria::{Criterion, Operator};
use openecraft_view::quick_inputs::quick_inputs;

/// The boxes of all navigators.
#[derive(Default)]
pub struct QuickInputs {
    /// The box being typed into (view and input) and its text.
    draft: Option<((String, String), String)>,
    values: Option<Values>,
}

/// The property of a line as a reader knows it.
fn title(prj: &Project, line: &Criterion) -> String {
    let key = line.property.trim();
    properties::def(prj, key).map_or_else(|| key.to_string(), |d| d.title_of(key))
}

impl QuickInputs {
    /// Draws the boxes of the view the pane of `root` shows; nothing without one. A value counts from
    /// Enter, from leaving the box or from being chosen.
    pub fn ui(&mut self, ui: &mut egui::Ui, session: &Session, plugins: &Plugins, views: &mut PaneViews, root: &ReportRoot) {
        let def = views.drawn(plugins, &session.prj, root.clone());
        if let Some((name, value)) = self.boxes(ui, session, plugins, &def) {
            views.type_into(&def.name, &name, value);
            ui.ctx().request_repaint();
        }
    }

    /// The boxes of the filter of `def`, which has the values typed so far; gives the input that got another value.
    pub fn boxes(&mut self, ui: &mut egui::Ui, session: &Session, plugins: &Plugins, def: &ViewDef) -> Option<(String, String)> {
        let mut out = None;
        for q in quick_inputs(&def.filter) {
            let at = (def.name.clone(), q.name.clone());
            ui.push_id(&at, |ui| ui.horizontal(|ui| {
                ui.label(title(&session.prj, &q.line)).on_hover_text(&q.name);
                if q.line.not {
                    ui.weak(tr("not"));
                }
                ui.weak(q.line.operator.title());
                let mut line = q.line.clone();
                if let Some((_, typed)) = self.draft.as_ref().filter(|d| d.0 == at) {
                    line.value.clone_from(typed);
                }
                let width = (ui.available_width() - 40.0).clamp(60.0, 240.0);
                let hint = if q.line.operator == Operator::Is { "K*; Q?" } else { "" };
                let typed = ui.add(egui::TextEdit::singleline(&mut line.value).hint_text(hint).desired_width(width));
                if typed.changed() {
                    self.draft = Some((at.clone(), line.value.clone()));
                }
                let left = typed.lost_focus();
                let mut chosen = line.clone();
                values_menu(ui, &mut Of { session, plugins, def, values: &mut self.values }, &mut chosen);
                if left || chosen != line {
                    self.draft.take_if(|d| d.0 == at);
                    if chosen.value != q.line.value {
                        out = Some((q.name.clone(), chosen.value));
                    }
                }
            }));
        }
        out
    }
}

#[cfg(test)]
mod tests;
