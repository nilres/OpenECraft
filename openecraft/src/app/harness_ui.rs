use super::App;
use openecraft_core::cross_select;
use openecraft_panes::app::harnesses_pane::HarnessesOut;
use openecraft_shell::dock::{Pane, ToolPane};
use openecraft_i18n::tr_fmt;
pub(crate) use openecraft_panes::app::harness_ui::*;

impl App {
    /// The files the harness pane asked for, from the analysis of the project as it is now.
    pub(super) fn harness_outputs(&mut self, ctx: &egui::Context, out: &mut HarnessOut) {
        let Some(tag) = out.nailboard.take() else { return };
        self.when_analysed(ctx, format!("nailboard {tag}"), Vec::new(), move |app, ctx| {
            let name = format!("nailboard_{}.svg", tag.trim_start_matches(['-', '=', '+']).replace(['/', '\\', ' '], "_"));
            app.export_beside(ctx, name, ("SVG", "svg"), move |prj, an| {
                let nb = openecraft_core::nailboard::layout(prj, an, &tag).ok_or_else(|| tr_fmt!("Harness {} has no wires", tag))?;
                Ok(openecraft_core::nailboard::svg(&nb).into_bytes())
            });
        });
    }

    /// Does what the Harness navigator asked: the row chosen is selected on the page (the one shown, if it is
    /// there) and in the panel layout, whether or not both are kept in step.
    pub(super) fn harnesses_asked(&mut self, out: HarnessesOut) {
        if let Some(tag) = out.edit {
            self.harness_ui.sel = Some(tag);
            self.show_pane(Pane::Tool(ToolPane::Harnesses));
        }
        let Some((page, ids)) = out.select.and_then(|found| cross_select::on_one_page(&found, self.session.page)) else { return };
        let (prj, an) = (&self.session.prj, &self.session.analysis);
        let pick = cross_select::in_layout(prj, an, page, &ids.iter().copied().collect());
        self.panel_ui.cross_select(prj, an, &pick);
        self.goto_items(page, ids);
    }
}

#[cfg(test)]
mod tests;
