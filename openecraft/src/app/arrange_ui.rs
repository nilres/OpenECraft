use openecraft_i18n::{tr, tr_fmt};
use super::App;
use openecraft_core::arrange;
pub(crate) use openecraft_panes::app::arrange_ui::*;

impl App {
    /// Field for a typed point (tool bar): Enter places it like a click.
    pub(super) fn coordinate_field(&mut self, ui: &mut egui::Ui) {
        let r = ui
            .add(egui::TextEdit::singleline(&mut self.arrange_ui.coord).desired_width(80.0).hint_text(tr("x y")))
            .on_hover_text(tr("Type a point and press Enter: x y in mm, @dx dy relative to the last point, or @length<angle (degrees); it acts like a click of the current tool"));
        if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            match arrange::parse_point(&self.arrange_ui.coord, self.editor.last_point) {
                Some(q) => {
                    self.editor.typed = Some(q);
                    self.arrange_ui.coord.clear();
                }
                None => {
                    let ctx = ui.ctx().clone();
                    self.notify(&ctx, tr("Not a point: type x y, @dx dy or @length<angle"));
                }
            }
        }
    }

    pub(super) fn core_label_definition(&self) -> Option<u64> {
        if self.editor.selection.len() != 1 { return None; }
        self.session.prj.pages[self.session.page].cable_defs.iter().find(|d| self.editor.selection.contains(&d.id)).map(|d| d.id)
    }

    pub(super) fn start_core_label_alignment(&mut self) {
        if let Some(id) = self.core_label_definition().filter(|_| self.page_editable()) {
            self.arrange_ui.core_labels = Some((self.session.prj.pages[self.session.page].id, id, true, 0.8));
        }
    }

    fn core_label_window(&mut self, ctx: &egui::Context) {
        use openecraft_core::render;
        self.editor.core_label_preview.clear();
        let Some((page_id, id, mut before, mut gap)) = self.arrange_ui.core_labels else { return };
        let pi = self.session.page;
        if self.session.prj.pages[pi].id != page_id || !self.page_editable() {
            self.arrange_ui.core_labels = None; return;
        }
        let mut apply = false;
        let mut cancel = false;
        let (window, esc) = self.dialogs.window(ctx, tr("Align core labels…"), "core_label_align", None);
        let mut open = !esc;
        window.open(&mut open).resizable(false).show(ctx, |ui| {
            ui.label(tr("Preview only. Applying replaces the manual positions of these core labels."));
            ui.radio_value(&mut before, true, tr("Above / left of the definition line"));
            ui.radio_value(&mut before, false, tr("Below / right of the definition line"));
            ui.horizontal(|ui| {
                ui.label(tr("Clearance (mm)"));
                ui.add(egui::DragValue::new(&mut gap).range(0.5..=10.).clamp_existing_to_range(false).speed(0.1));
            });
            let labels = render::preview_core_labels(&self.session.prj, pi, id, before, gap);
            let conflicts = labels.iter().filter(|l| l.conflict).count();
            ui.label(tr_fmt!("{} core labels; {} placement conflicts", labels.len(), conflicts));
            if conflicts > 0 { ui.colored_label(crate::style::warning(), tr("No clear placement found. Change the side or clearance, or move the labels individually.")); }
            ui.horizontal(|ui| {
                apply = ui.add_enabled(!labels.is_empty() && conflicts == 0, egui::Button::new(tr("Apply"))).clicked();
                cancel = ui.button(tr("Cancel")).clicked();
            });
            self.editor.core_label_preview = labels;
            self.editor.core_label_preview_page = Some(page_id);
        });
        if apply && self.page_editable() {
            let step = Step::AlignCoreLabels { page: pi, page_id, definition: id, before, gap };
            if let Err(error) = arrange_step(&mut self.session, step) {
                self.notify(ctx, error);
            }
        }
        if !open || apply || cancel {
            self.arrange_ui.core_labels = None;
            self.editor.core_label_preview.clear();
        } else { self.arrange_ui.core_labels = Some((page_id, id, before, gap)); }
    }

    pub(super) fn arrange_windows(&mut self, ctx: &egui::Context) {
        self.core_label_window(ctx);
        let page = self.session.page;
        if self.arrange_ui.show_move {
            let mut apply = false;
            let mut cancel = false;
            let (window, esc) = self.dialogs.window(ctx, tr("Move selection by"), "move_by", None);
            let mut open = !esc;
            let st = &mut self.arrange_ui;
            window.open(&mut open).resizable(false).show(ctx, |ui| {
                egui::Grid::new("movesel").num_columns(2).show(ui, |ui| {
                    ui.label(tr("Horizontal (mm)"));
                    ui.add(egui::DragValue::new(&mut st.move_by.0).range(-1e6..=1e6).clamp_existing_to_range(false).speed(1.0));
                    ui.end_row();
                    ui.label(tr("Vertical (mm, downwards)"));
                    ui.add(egui::DragValue::new(&mut st.move_by.1).range(-1e6..=1e6).clamp_existing_to_range(false).speed(1.0));
                    ui.end_row();
                });
                ui.horizontal(|ui| {
                    apply = ui.add_enabled(moves(st.move_by), egui::Button::new(tr("Move"))).clicked();
                    cancel = ui.button(tr("Cancel")).clicked();
                });
            });
            if apply && !self.editor.selection.is_empty() && self.page_editable() {
                let (dx, dy) = self.arrange_ui.move_by;
                let items = self.editor.items(&self.session.prj, page);
                let page_id = self.session.prj.pages[page].id;
                let step = Step::MoveSelection { page, page_id, items, by: (dx, dy), keep: self.editor.keep_connections };
                if let Err(error) = arrange_step(&mut self.session, step) {
                    self.notify(ctx, error);
                }
            }
            self.arrange_ui.show_move = open && !apply && !cancel;
        }
        if self.arrange_ui.show_copy {
            let mut apply = false;
            let mut cancel = false;
            let (window, esc) = self.dialogs.window(ctx, tr("Multiple copy"), "multiple_copy", None);
            let mut open = !esc;
            let st = &mut self.arrange_ui;
            window.open(&mut open).resizable(false).show(ctx, |ui| {
                ui.label(tr("Copies the selection several times; devices get new tags, terminals new numbers."));
                egui::Grid::new("multicopy").num_columns(2).show(ui, |ui| {
                    ui.label(tr("Copies"));
                    ui.add(egui::DragValue::new(&mut st.count).range(1..=100).clamp_existing_to_range(false));
                    ui.end_row();
                    ui.label(tr("Horizontal (mm)"));
                    ui.add(egui::DragValue::new(&mut st.copy_by.0).range(-1e6..=1e6).clamp_existing_to_range(false).speed(1.0));
                    ui.end_row();
                    ui.label(tr("Vertical (mm, downwards)"));
                    ui.add(egui::DragValue::new(&mut st.copy_by.1).range(-1e6..=1e6).clamp_existing_to_range(false).speed(1.0));
                    ui.end_row();
                });
                ui.horizontal(|ui| {
                    apply = ui.add_enabled(moves(st.copy_by), egui::Button::new(tr("Copy"))).clicked();
                    cancel = ui.button(tr("Cancel")).clicked();
                });
            });
            if apply && !self.editor.selection.is_empty() && self.page_editable() {
                let (count, (dx, dy)) = (self.arrange_ui.count, self.arrange_ui.copy_by);
                let items = self.editor.items(&self.session.prj, page);
                let page_id = self.session.prj.pages[page].id;
                match arrange_step(&mut self.session, Step::MultipleCopy { page, page_id, items, count, by: (dx, dy) }) {
                    Ok(Done::Copied(ids)) => {
                        self.notify(ctx, if ids.len() == 1 { tr("1 item copied").to_string() } else { tr_fmt!("{} items copied", ids.len()) });
                        self.editor.selection = ids;
                    }
                    Ok(_) => {}
                    Err(error) => self.notify(ctx, error),
                }
            }
            self.arrange_ui.show_copy = open && !apply && !cancel;
        }
    }
}

#[cfg(test)]
mod tests;
