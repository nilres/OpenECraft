use super::App;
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
}

#[cfg(test)]
mod tests;
