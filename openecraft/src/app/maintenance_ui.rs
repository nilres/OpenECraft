//! Project › Maintenance: compress the project and drop resolved check messages, through
//! the commands `compress_project` and `remove_resolved_state`, each one undo step.

use super::App;
use egui::RichText;
use openecraft_core::maintenance::{self, Opts, Plan};
use openecraft_i18n::{tr, tr_fmt};
use serde_json::{json, Value};

/// The open window: what to remove and what that is.
pub struct Maintenance {
    opts: Opts,
    plan: Plan,
}

/// The arguments of `compress_project` that remove what `opts` names.
fn compress_args(opts: &Opts) -> Value {
    json!({ "dry_run": false, "parts": opts.parts, "structure": opts.structure, "translations": opts.translations, "schemes": opts.schemes, "unknown": opts.unknown })
}

impl App {
    pub(super) fn open_maintenance(&mut self) {
        let opts = Opts::default();
        self.maintenance = Some(Maintenance { plan: maintenance::plan(&self.session.prj, &opts), opts });
    }

    pub(super) fn maintenance_window(&mut self, ctx: &egui::Context) {
        let Some(m) = &mut self.maintenance else { return };
        let (window, esc) = self.dialogs.window(ctx, tr("Project maintenance"), "project_maintenance", None);
        let mut open = !esc;
        let (mut changed, mut compress, mut resolved) = (false, false, false);
        window.open(&mut open).resizable(false).show(ctx, |ui| {
            let r = &m.plan.remove;
            changed |= ui.checkbox(&mut m.opts.parts, tr_fmt!("Parts nothing in the project names ({})", r.parts.len())).changed();
            changed |= ui.checkbox(&mut m.opts.structure, tr_fmt!("Structure identifiers nothing uses ({})", r.structure.len())).changed();
            changed |= ui.checkbox(&mut m.opts.translations, tr_fmt!("Translations of texts that are gone ({})", r.translations.len())).changed();
            changed |= ui.checkbox(&mut m.opts.schemes, tr_fmt!("Property arrangements nothing uses ({})", r.schemes.len())).changed();
            changed |= ui.checkbox(&mut m.opts.unknown, tr_fmt!("Property values no definition explains ({})", m.plan.unknown)).changed();
            let k = &m.plan.kept;
            let kept = k.parts.len() + k.structure.len() + k.translations.len() + k.schemes.len();
            if kept > 0 {
                ui.label(RichText::new(tr_fmt!("{} stay because a revision shows them", kept)).weak());
            }
            let any = r.parts.len() + r.structure.len() + r.translations.len() + r.schemes.len() + m.plan.unknown > 0;
            compress = ui.add_enabled(any, egui::Button::new(tr("Compress project"))).clicked();
            ui.separator();
            resolved = ui.button(tr("Remove resolved check messages")).on_hover_text(tr("Drops the accepted check messages that no finding matches any more")).clicked();
        });
        let args = compress_args(&m.opts);
        let opts = m.opts;
        if !open {
            self.maintenance = None;
            return;
        }
        let result = if compress {
            Some(super::plugins_ui::run_named(&mut self.session, &self.plugins, "compress_project", args))
        } else if resolved {
            Some(super::plugins_ui::run_named(&mut self.session, &self.plugins, "remove_resolved_state", json!({})))
        } else {
            None
        };
        match result {
            Some(Ok(v)) if resolved => self.notify(ctx, tr_fmt!("{} resolved check messages removed", v["removed"].as_array().map_or(0, Vec::len))),
            Some(Ok(_)) => self.notify(ctx, tr("Project compressed")),
            Some(Err(e)) => self.notify_error(ctx, e),
            None => {}
        }
        if changed || compress {
            self.maintenance = Some(Maintenance { plan: maintenance::plan(&self.session.prj, &opts), opts });
        }
    }
}

#[cfg(test)]
mod tests;
