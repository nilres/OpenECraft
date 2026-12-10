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
    /// The state of the history the plan was made for: an undo or another change makes it again.
    state: u64,
}

/// The arguments of `compress_project` that remove what `opts` names.
fn compress_args(opts: &Opts) -> Value {
    json!({ "dry_run": false, "parts": opts.parts, "structure": opts.structure, "translations": opts.translations, "schemes": opts.schemes, "unknown": opts.unknown })
}

impl App {
    pub(super) fn open_maintenance(&mut self) {
        // Values of a newer version are only removed when asked for.
        let opts = Opts { unknown: false, ..Opts::default() };
        self.maintenance = Some(Maintenance { plan: maintenance::plan(&self.session.prj, &Opts::default()), opts, state: self.session.history.state() });
    }

    pub(super) fn maintenance_window(&mut self, ctx: &egui::Context) {
        // The counts show every kind, also those left out, of the project as it is now.
        let state = self.session.history.state();
        if let Some(m) = self.maintenance.as_mut().filter(|m| m.state != state) {
            m.plan = maintenance::plan(&self.session.prj, &Opts::default());
            m.state = state;
        }
        let Some(m) = &mut self.maintenance else { return };
        let (window, esc) = self.dialogs.window(ctx, tr("Project maintenance"), "project_maintenance", None);
        let mut open = !esc;
        let (mut compress, mut resolved) = (false, false);
        window.open(&mut open).resizable(false).show(ctx, |ui| {
            let r = &m.plan.remove;
            ui.checkbox(&mut m.opts.parts, tr_fmt!("Parts nothing in the project names ({})", r.parts.len()));
            ui.checkbox(&mut m.opts.structure, tr_fmt!("Structure identifiers nothing uses ({})", r.structure.len()));
            ui.checkbox(&mut m.opts.translations, tr_fmt!("Translations of texts that are gone ({})", r.translations.len()));
            ui.checkbox(&mut m.opts.schemes, tr_fmt!("Property arrangements nothing uses ({})", r.schemes.len()));
            ui.checkbox(&mut m.opts.unknown, tr_fmt!("Property values no definition explains ({})", m.plan.unknown));
            let k = &m.plan.kept;
            let kept = k.parts.len() + k.structure.len() + k.translations.len() + k.schemes.len();
            if kept > 0 {
                ui.label(RichText::new(tr_fmt!("{} stay because a revision shows them", kept)).weak());
            }
            let o = &m.opts;
            let any = [(o.parts, r.parts.len()), (o.structure, r.structure.len()), (o.translations, r.translations.len()), (o.schemes, r.schemes.len()), (o.unknown, m.plan.unknown)].iter().any(|&(on, n)| on && n > 0);
            compress = ui.add_enabled(any, egui::Button::new(tr("Compress project"))).clicked();
            ui.separator();
            resolved = ui.button(tr("Remove resolved check messages")).on_hover_text(tr("Drops the accepted check messages that no finding matches any more")).clicked();
        });
        let args = compress_args(&m.opts);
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
        if let (true, Some(m)) = (compress || resolved, &mut self.maintenance) {
            m.plan = maintenance::plan(&self.session.prj, &Opts::default());
            m.state = self.session.history.state();
        }
    }
}

#[cfg(test)]
mod tests;
