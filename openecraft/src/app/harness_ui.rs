use super::App;
pub(crate) use openecraft_panes::app::harness_ui::*;

impl App {
    /// The files the harness pane asked for, from the analysis of the project as it is now.
    pub(super) fn harness_outputs(&mut self, ctx: &egui::Context, out: &mut HarnessOut) {
        if out.nailboard.is_none() {
            return;
        }
        self.session.analysis_now(&self.plugins);
        let nailboard = out.nailboard.take().and_then(|tag| openecraft_core::nailboard::layout(&self.session.prj, &self.session.analysis, &tag)).map(|nb| {
            let name = format!("nailboard_{}.svg", nb.tag.trim_start_matches(['-', '=', '+']).replace(['/', '\\', ' '], "_"));
            (name, openecraft_core::nailboard::svg(&nb))
        });
        if let Some((name, svg)) = nailboard {
            self.export(ctx, name, ("SVG", "svg"), svg);
        }
    }
}

#[cfg(test)]
mod tests;
