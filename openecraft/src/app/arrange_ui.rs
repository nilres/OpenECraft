use openecraft_i18n::{tr, tr_fmt};
use super::App;
use crate::commands::Cmd;
use openecraft_core::arrange::{self};
use openecraft_core::geom::p;
use openecraft_core::routing;
pub(crate) use openecraft_panes::app::arrange_ui::*;

impl App {
    /// Field for a typed point (tool bar): Enter places it like a click.
    pub(super) fn coordinate_field(&mut self, ui: &mut egui::Ui) {
        let r = ui
            .add(egui::TextEdit::singleline(&mut self.arrange_ui.coord).desired_width(80.0).hint_text(tr("x y")))
            .on_hover_text(tr("Type a point and press Enter: x y in mm from the base point, @dx dy relative to the last point, @length<angle (degrees) or !x y on the page; it acts like a click of the current tool"));
        if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            let (ctx, text) = (ui.ctx().clone(), self.arrange_ui.coord.clone());
            if self.type_point(&ctx, &text) {
                self.arrange_ui.coord.clear();
            }
        }
    }

    /// The id of the page worked in (its base point); 0 without pages.
    fn shown_page_id(&self) -> u64 {
        self.session.prj.pages.get(self.session.page).map_or(0, |pg| pg.id)
    }

    /// A typed point (the coordinate field, the coordinate window) goes to the tool like a
    /// click; a text that is no point is reported. True when it was a point.
    pub(super) fn type_point(&mut self, ctx: &egui::Context, text: &str) -> bool {
        match self.editor.coords.parse(self.shown_page_id(), text, self.editor.last_point) {
            Some(q) => {
                self.editor.typed = Some(q);
                true
            }
            None => {
                self.notify(ctx, tr("Not a point: type x y, @dx dy, @length<angle or !x y"));
                false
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
            render::align_core_labels(self.session.prj.legacy_mut(), pi, id, before, gap);
        }
        if !open || apply || cancel {
            self.arrange_ui.core_labels = None;
            self.editor.core_label_preview.clear();
        } else { self.arrange_ui.core_labels = Some((page_id, id, before, gap)); }
    }

    /// Enter coordinates: a point typed while a tool waits for one goes to it like a click;
    /// the window stays open for the next point until Esc or Close. Enter on the empty field
    /// ends the wire or shape drawn; Esc while the base point is picked cancels picking first.
    fn coordinate_window(&mut self, ctx: &egui::Context) {
        let Some(mut text) = self.editor.coords.entry.take() else { return };
        let waits = self.cmd_enabled(Cmd::EnterCoordinates);
        let (window, esc) = self.dialogs.window(ctx, tr("Enter coordinates"), "enter_coordinates", None);
        let cancel_picking = esc && self.editor.coords.picking_base;
        if cancel_picking {
            self.editor.coords.picking_base = false;
        }
        let mut open = (cancel_picking || !esc) && waits;
        let (mut close, mut apply, mut finish) = (false, false, false);
        // Only when the window opens or after a point: the page keeps its keys otherwise.
        let focus = std::mem::take(&mut self.editor.coords.entry_focus);
        let base = self.editor.coords.base_text(self.shown_page_id());
        window.open(&mut open).resizable(false).show(ctx, |ui| {
            ui.label(tr("x y from the base point · @dx dy or @length<angle from the last point · !x y on the page (always mm, also in grid units; degrees counter-clockwise) · Enter on the empty field ends the shape"));
            let r = ui.add(egui::TextEdit::singleline(&mut text).desired_width(220.0).hint_text(tr("x y")));
            if focus {
                r.request_focus();
            }
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            ui.horizontal(|ui| {
                let ok = ui.button(tr("Apply")).clicked();
                close = ui.button(tr("Close")).clicked();
                apply = (enter || ok) && !text.trim().is_empty();
                finish = enter && text.trim().is_empty();
            });
            match &base {
                Some((x, y)) => ui.weak(tr_fmt!("Base point: {} / {} mm", x, y)),
                None => ui.weak(tr("Base point: page origin")),
            };
        });
        if apply && self.type_point(ctx, &text) {
            text.clear();
            self.editor.coords.entry_focus = true;
        }
        if finish {
            self.editor.coords.finish = true;
            self.editor.coords.entry_focus = true;
        }
        if open && !close {
            self.editor.coords.entry = Some(text);
        }
    }

    pub(super) fn arrange_windows(&mut self, ctx: &egui::Context) {
        self.coordinate_window(ctx);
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
                    ui.add(egui::DragValue::new(&mut st.move_by.0).speed(1.0));
                    ui.end_row();
                    ui.label(tr("Vertical (mm, downwards)"));
                    ui.add(egui::DragValue::new(&mut st.move_by.1).speed(1.0));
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
                routing::move_selection_keeping(self.session.prj.legacy_mut(), page, &items, p(dx, dy), self.editor.keep_connections);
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
                    ui.add(egui::DragValue::new(&mut st.copy_by.0).speed(1.0));
                    ui.end_row();
                    ui.label(tr("Vertical (mm, downwards)"));
                    ui.add(egui::DragValue::new(&mut st.copy_by.1).speed(1.0));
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
                let ids = arrange::multiple_copy(self.session.prj.legacy_mut(), page, &items, count, p(dx, dy));
                self.notify(ctx, if ids.len() == 1 { tr("1 item copied").to_string() } else { tr_fmt!("{} items copied", ids.len()) });
                self.editor.selection = ids;
            }
            self.arrange_ui.show_copy = open && !apply && !cancel;
        }
    }
}

#[cfg(test)]
mod tests;
