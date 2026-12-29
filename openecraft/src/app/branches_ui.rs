use super::after_files::Need;
use super::App;
use crate::dock::{Pane, ToolPane};
use openecraft_i18n::tr_fmt;
pub(crate) use openecraft_panes::app::branches_ui::*;

impl App {
    /// Does what the Branches pane asked: what reads or writes a branch once the files have the last edits.
    pub(super) fn branches_asked(&mut self, ctx: &egui::Context, out: BranchesOut) {
        for e in out.errors {
            self.notify_error(ctx, e);
        }
        for n in out.notes {
            self.notify_ok(ctx, n);
        }
        if let Some(act) = out.act {
            self.after_files(ctx, Need::Branches, |app, ctx| {
                let out = go_on(&mut app.session, &mut app.branches_ui, act);
                app.branches_asked(ctx, out);
                if app.branches_ui.asks() && app.projects.front != app.current {
                    let name = app.project_label(app.current);
                    app.notify_warning(ctx, tr_fmt!("The merge or update of a branch of {} needs your answer in the Project branches pane", name));
                }
            });
        }
        if let Some(target) = out.switch {
            self.session.keep_discarded();
            self.after_files(ctx, Need::Branches, move |app, ctx| {
                if let Err(e) = app.switch_branch(ctx, target.as_deref()) {
                    app.notify_error(ctx, e);
                }
            });
        }
        if let Some(name) = out.review {
            self.after_files(ctx, Need::Branches, move |app, ctx| app.review_branch(ctx, &name));
        }
    }

    /// The review compares the branch shown with its start.
    fn review_branch(&mut self, ctx: &egui::Context, name: &str) {
        let shown = if self.session.branch_name() == Some(name) { Ok(()) } else { self.switch_branch(ctx, Some(name)) };
        match shown.and_then(|()| self.session.read_branch(name)) {
            Ok(b) => {
                self.compare_ui.set_kept(tr_fmt!("Start of the branch {}", name), b.base);
                self.show_pane(Pane::Tool(ToolPane::Compare));
            }
            Err(e) => self.notify_error(ctx, e),
        }
    }
}

#[cfg(test)]
mod tests;
