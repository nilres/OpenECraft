use openecraft_i18n::tr;
use super::App;
use crate::io::Purpose;
use openecraft_core::letter_codes::{self, LetterScheme};
use openecraft_core::model::Project;
use openecraft_core::structure_edit;
pub(crate) use openecraft_panes::app::structure_ui::*;

impl App {
    /// Runs a click of the Structure pane.
    pub(super) fn structure_action(&mut self, ctx: &egui::Context, action: Action) {
        match action {
            Action::LoadTemplate => self.io.open(ctx, Purpose::StructureTemplate),
            Action::SaveTemplate => {
                let json = self.session.prj.structures.to_json();
                self.export(ctx, "structure.json".into(), (tr("OpenECraft structure template"), "json"), json);
            }
            Action::SortPages => self.run(ctx, crate::commands::Cmd::SortPages),
            Action::Edit(Step::Rename(a, old, new, alone)) => {
                let edit = (old.clone(), new.clone());
                self.structure_edit(ctx, "rename_structure", Step::Rename(a, old, new, alone), move |prj| rename(prj, a, &edit.0, &edit.1, alone));
            }
            Action::Edit(Step::Bulk(aspect, edit, merge)) => {
                let changes = structure_edit::plan(&self.session.prj, aspect, &edit);
                let command = if edit == structure_edit::Edit::UpperCase { "upper_case_structure" } else { "replace_in_structure" };
                self.structure_edit(ctx, command, Step::Bulk(aspect, edit, merge), move |prj| structure_edit::apply(prj, &changes, merge));
            }
            Action::Edit(Step::ConvertLetters(s)) => self.convert_letter_codes(ctx, s),
            Action::Edit(step) => match structure_step(&mut self.session, &self.plugins, step) {
                Ok(Some(text)) => self.notify(ctx, text),
                Ok(None) => {}
                Err(e) => self.notify_error(ctx, e),
            },
        }
    }

    /// Runs `step`; on released pages the prompt offers the next revision, which takes the same `edit`.
    pub(super) fn structure_edit(&mut self, ctx: &egui::Context, label: &'static str, step: Step, edit: impl Fn(&mut Project) -> Result<usize, String> + 'static) {
        openecraft_core::model::released::clear();
        match structure_step(&mut self.session, &self.plugins, step) {
            Ok(text) => self.notify(ctx, text.unwrap_or_default()),
            Err(e) => {
                let asked = openecraft_core::model::released::take(&e).is_some_and(|refusal| self.ask_next_revision(label, refusal, move |prj| edit(prj).map(|_| ())));
                if !asked {
                    self.notify_error(ctx, e);
                }
            }
        }
    }

    /// Renames the devices to the letter codes of the scheme `s`; released pages are offered the next revision.
    pub(super) fn convert_letter_codes(&mut self, ctx: &egui::Context, s: LetterScheme) {
        openecraft_core::model::released::clear();
        match structure_step(&mut self.session, &self.plugins, Step::ConvertLetters(s.clone())) {
            Ok(text) => self.notify(ctx, text.unwrap_or_default()),
            Err(e) => {
                let asked = openecraft_core::model::released::take(&e).is_some_and(|refusal| self.ask_next_revision("convert_letter_codes", refusal, move |prj| letter_codes::convert(prj, &s).map(|_| ())));
                if !asked {
                    self.notify_error(ctx, e);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
