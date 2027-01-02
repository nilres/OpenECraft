use openecraft_i18n::{tr, tr_fmt};
use super::App;
use openecraft_core::model::*;
use openecraft_core::wirenum;
use egui::RichText;
pub(crate) use openecraft_panes::app::cables_ui::*;
use openecraft_panes::app::designation_schemes_ui::{counter_rows, filter_rows, groups_row, run_filter, schemes_row, Part, RowOut};
use crate::dock::{Pane, ToolPane};

impl App {
    /// The schemes of the numbering of wires or devices above their settings.
    pub(super) fn designation_schemes_row(&mut self, ui: &mut egui::Ui, part: Part) {
        match schemes_row(ui, &self.session.prj, part, &mut self.numbering_ui.scheme) {
            Some(RowOut::Run(name, args)) => {
                let ctx = ui.ctx().clone();
                self.named_step(&ctx, name, args);
            }
            Some(RowOut::Edit(name)) => {
                self.schemes_ui.show(&self.session.prj, openecraft_core::model::designation_schemes::KIND, &name);
                self.show_pane(Pane::Tool(ToolPane::Schemes));
            }
            None => {}
        }
    }

    pub(super) fn wire_numbering_body(&mut self, ui: &mut egui::Ui) {
        let ctx = &ui.ctx().clone();
        self.designation_schemes_row(ui, Part::Wires);
        let (mut number, mut remove) = (false, false);
        let units = wirenum::units(&self.session.prj, &self.session.analysis.open);
        let nets: Vec<&openecraft_core::netlist::Net> = units.iter().map(|n| &**n).filter(|n| !n.wires.is_empty() && !n.pins.is_empty()).collect();
        let points = openecraft_core::conndef::Index::all(&self.session.prj);
        let numbered = nets.iter().filter(|n| !wirenum::number_in(&self.session.prj, &points, n).is_empty()).count();
        let total = nets.len();
        let mut settings = self.session.prj.wire_numbering.clone();
        let wrong = wirenum::check(&self.session.prj, &settings).err();
        let can_number = self.plugins.command("renumber_wires").is_some();
        ui.scope(|ui| {
            let s = &mut settings;
            openecraft_ui::ui_kit::card(ui, |ui| {
                for per in NumberPer::ALL {
                    ui.radio_value(&mut s.per, per, per.title());
                }
                ui.label(RichText::new(match s.per {
                    NumberPer::Connection => tr("Every connection gets one number for all its wires; the two sides of a terminal are separate connections."),
                    NumberPer::Wire => tr("Every wire between two connection points gets its own number, e.g. for pre-cut wires: a connection looped from A over B to C gets two."),
                }).weak());
            });
            openecraft_ui::ui_kit::card(ui, |ui| {
                for scheme in NumberScheme::ALL {
                    if ui.radio(s.scheme == scheme, scheme.title()).clicked() {
                        s.set_scheme(scheme);
                    }
                }
                openecraft_ui::ui_kit::hairline(ui);
                egui::Grid::new("numbering").num_columns(2).min_col_width(110.0).spacing([14.0, 6.0]).show(ui, |ui| {
                    ui.label(tr("Prefix"));
                    ui.add(egui::TextEdit::singleline(&mut s.prefix).desired_width(80.0).hint_text(tr("e.g. W")));
                    ui.end_row();
                    ui.label(tr("Start at"));
                    ui.add(egui::DragValue::new(&mut s.start).range(0..=1_000_000).clamp_existing_to_range(false));
                    ui.end_row();
                    ui.label(tr("Step"));
                    ui.add(egui::DragValue::new(&mut s.step).range(1..=1000).clamp_existing_to_range(false));
                    ui.end_row();
                    ui.label(tr("Digits"));
                    ui.add(egui::DragValue::new(&mut s.digits).range(0..=9).clamp_existing_to_range(false)).on_hover_text(tr("Minimum digits of the counter (leading zeros)"));
                    ui.end_row();
                    counter_rows(ui, s);
                    filter_rows(ui, &self.session.prj, &mut s.filter);
                });
                if s.scheme == NumberScheme::Format {
                    ui.label(RichText::new(tr("Placeholders: {n} counter (counted per value of the rest), {page}, {column}, {row}, {potential}, {kind}, {color}, {cross_section}. Without {n}, connections with the same text share the number.")).weak());
                }
                if s.scheme == NumberScheme::Expression {
                    ui.label(RichText::new(tr("Names: n (counter), page, column, row, potential, kind, color, cross_section, and with a value behind them page, connection, potential, source, target and object: source.tag, potential.voltage. alpha(n, \"AKS\") counts A, K, S, AA; pad(n, 3, \"_\") fills the counter; hide_if(row, row = \"A\") leaves a value out.")).weak());
                }
                if let Some(e) = &wrong {
                    ui.colored_label(crate::style::error(), e);
                }
                groups_row(ui, &self.session.prj);
                ui.checkbox(&mut s.hidden, tr("Do not show the numbers on the pages")).on_hover_text(tr("Labels placed on a wire still show them"));
                ui.checkbox(&mut self.numbering_overwrite, tr("Include manually set numbers"));
            });
            openecraft_ui::ui_kit::card(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(if s.per == NumberPer::Wire { tr_fmt!("{} of {} wires numbered", numbered, total) } else { tr_fmt!("{} of {} connections numbered", numbered, total) });
                    run_filter(ui, &self.session.prj, &mut self.numbering_ui.run_filter);
                    number = ui.add_enabled(can_number && wrong.is_none(), egui::Button::new(tr("Number wires"))).on_disabled_hover_text(wrong.as_deref().unwrap_or(tr("The plugin of wiring is switched off"))).clicked();
                    remove = ui.button(tr("Remove numbers")).clicked();
                });
            });
        });
        if let Err(e) = open_numbering(&mut self.session, settings) {
            self.notify(ctx, e);
        }
        if number {
            match number_wires(&mut self.session, &self.plugins, self.numbering_overwrite, &self.numbering_ui.run_filter) {
                Ok(n) => {
                    let text = if self.session.prj.wire_numbering.per == NumberPer::Wire { tr_fmt!("{} wires numbered", n) } else { tr_fmt!("{} connections numbered", n) };
                    self.notify(ctx, text);
                }
                Err(e) => self.notify(ctx, e),
            }
        }
        if remove {
            match remove_numbers(&mut self.session, self.numbering_overwrite) {
                Ok(n) => self.notify(ctx, tr_fmt!("Numbers removed from {} wires", n)),
                Err(e) => self.notify(ctx, e),
            }
        }
    }
}

#[cfg(test)]
mod tests;
