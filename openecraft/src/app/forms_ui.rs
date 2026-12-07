//! Forms window: title block editor (lines, rectangles, texts with placeholders)
//! and report forms (columns, order, rows per page, own drawn forms).

use openecraft_ui::icons::{self, Icon};
use openecraft_i18n::{tr, tr_fmt};
use super::App;
use crate::editor::{EguiDraw, Palette, Textures};
use openecraft_core::forms::{self, Form, FormItem, FormLibrary, Picture, ReportForm};
use openecraft_core::geom::{p, P};
use crate::io::Purpose;
use openecraft_core::model::{ReportId, ReportKind};
use openecraft_core::render::Ink;
use openecraft_core::params::Text;
use openecraft_core::symbols::Anchor;
use crate::handles::{Handle, Handles, Turn};
use egui::{vec2, PointerButton, Pos2, RichText, Sense, Stroke};
use openecraft_core::grips::form as form_grips;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Tab {
    #[default]
    TitleBlocks,
    Reports,
    Frames,
    PageTemplates,
}

#[derive(Default)]
pub struct FormsUi {
    pub open: bool,
    tab: Tab,
    /// Name of the edited title block.
    form: String,
    item: Option<usize>,
    drag: Option<P>,
    /// The grip of the selected element being dragged and the point it was last
    /// dragged to.
    grip: Option<(form_grips::Grab, Option<P>)>,
    /// The selected element being turned.
    turning: Option<(form_grips::Turning, Turn)>,
    report: Option<ReportId>,
    /// Edited report scheme; empty: the report's form.
    scheme: String,
    /// Part of a drawn report form being edited: the row drawing (or the page graphics).
    pub(super) layout_row: bool,
    /// Textures of the pictures in the previews.
    pub(super) textures: Textures,
    /// The selected image element asks for a file.
    choose_picture: bool,
    /// File chosen for the selected image element.
    picture: Option<Picture>,
}

impl FormsUi {
    pub(super) fn select(&mut self, item: Option<usize>) {
        self.item = item;
    }

    pub(super) fn selected(&self) -> Option<usize> {
        self.item
    }

    pub fn busy(&self) -> bool {
        self.drag.is_some() || self.grip.is_some() || self.turning.is_some()
    }

    /// A file was chosen for the selected image element.
    pub fn picture_loaded(&mut self, pic: Picture) {
        self.picture = Some(pic);
    }

    /// Opens the report form of a report.
    pub fn open_report(&mut self, kind: ReportId) {
        self.open = true;
        self.tab = Tab::Reports;
        self.report = Some(kind);
    }
}

enum Action {
    Import,
    Export,
    /// Load the company's form library of the parts server.
    LoadCompany,
    /// Store the project's own forms as the company's form library.
    PublishCompany,
}

impl App {
    pub(super) fn forms_pane(&mut self, ui: &mut egui::Ui) {
        let ctx = &ui.ctx().clone();
        let mut action = None;
        let mut template_action = None;
        ui.scope(|ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.forms_ui.tab, Tab::TitleBlocks, RichText::new(tr("Title blocks")).strong());
                ui.selectable_value(&mut self.forms_ui.tab, Tab::Reports, RichText::new(tr("Report forms")).strong());
                ui.selectable_value(&mut self.forms_ui.tab, Tab::Frames, RichText::new(tr("Plot frames")).strong());
                ui.selectable_value(&mut self.forms_ui.tab, Tab::PageTemplates, RichText::new(tr("Page templates")).strong());
            });
            ui.separator();
            match self.forms_ui.tab {
                Tab::TitleBlocks => action = self.title_block_tab(ui),
                Tab::Reports => action = self.report_form_tab(ui),
                Tab::Frames => self.frame_tab(ui),
                Tab::PageTemplates => template_action = self.template_tab(ui),
            }
        });
        if let Some(a) = template_action {
            self.template_action(ctx, a);
        }
        if std::mem::take(&mut self.forms_ui.choose_picture) {
            self.io.open(ctx, Purpose::FormImage);
        }
        match action {
            Some(Action::LoadCompany) => self.parts_ui.server.library(ctx, openecraft_parts::api::FORMS_LIBRARY),
            Some(Action::PublishCompany) => {
                let json = serde_json::to_string(&FormLibrary::of(&self.session.prj)).unwrap_or_default();
                self.parts_ui.server.save_library(ctx, openecraft_parts::api::FORMS_LIBRARY, &json);
            }
            Some(Action::Import) => self.io.open(ctx, Purpose::Forms),
            Some(Action::Export) => {
                let lib = FormLibrary::of(&self.session.prj);
                let json = serde_json::to_string_pretty(&lib).unwrap_or_default();
                self.export(ctx, "title_blocks.json".into(), (tr("OpenECraft title blocks"), "json"), json);
            }
            None => {}
        }
    }

    #[allow(clippy::too_many_lines)]
    fn title_block_tab(&mut self, ui: &mut egui::Ui) -> Option<Action> {
        let mut action = None;
        let names = forms::names(&self.session.prj);
        let server_ok = !self.parts_ui.server.read_only() && !self.parts_ui.server.busy();
        let fu = &mut self.forms_ui;
        let prj = self.session.prj.legacy_mut();
        if !names.contains(&fu.form) {
            fu.form = if prj.forms.default_title_block.is_empty() { forms::STANDARD.into() } else { prj.forms.default_title_block.clone() };
            fu.item = None;
        }
        let custom = prj.forms.title_blocks.iter().position(|f| f.name == fu.form);
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Title block"));
            egui::ComboBox::from_id_salt("tbsel").selected_text(&fu.form).width(180.0).show_ui(ui, |ui| {
                for n in &names {
                    let tag = if prj.forms.title_blocks.iter().any(|f| &f.name == n) { "" } else { "  (built-in)" };
                    if ui.selectable_label(&fu.form == n, format!("{n}{tag}")).clicked() {
                        fu.form = n.clone();
                        fu.item = None;
                    }
                }
            });
            if ui.button(tr("Copy as new")).on_hover_text(tr("Editable copy of this title block")).clicked() {
                let mut f = forms::find(prj, &fu.form).into_owned();
                let mut name = format!("{} (copy)", f.name);
                while names.contains(&name) {
                    name.push('+');
                }
                f.name = name.clone();
                prj.forms.title_blocks.push(f);
                fu.form = name;
                fu.item = None;
            }
            if ui.button(tr("New empty")).clicked() {
                let mut name = "My title block".to_string();
                while names.contains(&name) {
                    name.push('+');
                }
                let line = FormItem::line(p(0.0, 0.0), p(forms::AREA_W, 0.0), 0.5);
                prj.forms.title_blocks.push(Form { name: name.clone(), items: vec![line] });
                fu.form = name;
                fu.item = None;
            }
            let is_default = prj.forms.default_title_block == fu.form || (prj.forms.default_title_block.is_empty() && fu.form == forms::STANDARD);
            if ui.add_enabled(!is_default, egui::Button::new(tr("Use for all pages"))).on_hover_text(tr("Project default; pages can choose their own in the page properties")).clicked() {
                prj.forms.default_title_block = if fu.form == forms::STANDARD { String::new() } else { fu.form.clone() };
            }
            if let Some(ci) = custom {
                if icons::text_button(ui, Icon::Delete, tr("Delete")).on_hover_text(tr("Pages using it get the project default")).clicked() {
                    let name = prj.forms.title_blocks.remove(ci).name;
                    for pg in prj.pages.iter_mut().filter(|pg| pg.title_block == name) {
                        pg.title_block.clear();
                    }
                    if prj.forms.default_title_block == name {
                        prj.forms.default_title_block.clear();
                    }
                    fu.item = None;
                    return;
                }
            }
            ui.separator();
            if icons::text_button(ui, Icon::Upload, tr("Import…")).clicked() {
                action = Some(Action::Import);
            }
            if ui.add_enabled_ui(!prj.forms.title_blocks.is_empty(), |ui| icons::text_button(ui, Icon::Download, tr("Export…"))).inner.on_hover_text(tr("The project's own title blocks")).clicked() {
                action = Some(Action::Export);
            }
            ui.separator();
            ui.label(tr("Company library"));
            let tip = tr("Title blocks, report schemes and plot frames shared by all projects on the parts server (Parts › Parts server)");
            if ui.add_enabled(server_ok, egui::Button::new(tr("Load"))).on_hover_text(tip).clicked() {
                action = Some(Action::LoadCompany);
            }
            let own = !FormLibrary::of(prj).is_empty();
            if ui.add_enabled(server_ok && own, egui::Button::new(tr("Publish"))).on_hover_text(tr("Replaces the company library with the project's own title blocks, report schemes and plot frames (editors of the parts server)")).clicked() {
                action = Some(Action::PublishCompany);
            }
        });
        egui::CollapsingHeader::new(tr("Title block by page type")).id_salt("tbtypes").show(ui, |ui| {
            ui.weak(tr("For pages that choose none; before the plot frame's title block and the project default."));
            egui::Grid::new("tbtypegrid").num_columns(2).show(ui, |ui| {
                for (key, title) in forms::PAGE_TYPES {
                    ui.label(tr(title));
                    let current = prj.forms.page_type_title_blocks.get(key).cloned().unwrap_or_default();
                    let shown = if current.is_empty() { tr("(project default)").to_string() } else { current.clone() };
                    egui::ComboBox::from_id_salt(("tbtype", key)).selected_text(shown).width(200.0).show_ui(ui, |ui| {
                        if ui.selectable_label(current.is_empty(), tr("(project default)")).clicked() {
                            prj.forms.page_type_title_blocks.remove(key);
                        }
                        for n in &names {
                            if ui.selectable_label(&current == n, n).clicked() {
                                prj.forms.page_type_title_blocks.insert(key.to_string(), n.clone());
                            }
                        }
                    });
                    ui.end_row();
                }
            });
        });
        egui::CollapsingHeader::new(tr("Stamp")).id_salt("tbstamp").show(ui, |ui| stamp_editor(ui, prj));
        let used = (0..prj.pages.len()).filter(|&i| forms::title_block(prj, i).name == fu.form).count();
        ui.weak(tr_fmt!("Used on {} of {} pages", used, prj.pages.len()));
        let custom = prj.forms.title_blocks.iter().position(|f| f.name == fu.form);
        let page = self.session.page.min(prj.pages.len().saturating_sub(1));
        match custom {
            None => {
                ui.colored_label(crate::style::lock(), tr("Built-in title blocks are read only – use “Copy as new” to make your own."));
                let mut form = forms::find(prj, &fu.form).into_owned();
                preview(ui, fu, prj, page, &mut form, false);
            }
            Some(ci) => {
                let mut form = prj.forms.title_blocks[ci].clone();
                let old_name = form.name.clone();
                ui.horizontal(|ui| {
                    ui.label(tr("Name"));
                    ui.text_edit_singleline(&mut form.name);
                });
                preview(ui, fu, prj, page, &mut form, true);
                ui.separator();
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(380.0);
                        if let Some(i) = add_buttons(ui, &mut form.items, p(forms::AREA_W / 2.0, forms::AREA_H / 2.0), "{project}") {
                            fu.item = Some(i);
                        }
                        if let Some(i) = item_list(ui, "tbitems", &form.items, fu.item) {
                            fu.item = Some(i);
                        }
                    });
                    ui.separator();
                    ui.vertical(|ui| {
                        ui.set_width(330.0);
                        item_properties(ui, fu, &mut form.items);
                    });
                    ui.separator();
                    ui.vertical(|ui| {
                        ui.label(RichText::new(tr("Placeholders")).strong());
                        ui.weak(tr("Click to add to the selected text."));
                        egui::ScrollArea::vertical().id_salt("tbph").max_height(240.0).show(ui, |ui| {
                            for (ph, meaning) in forms::PLACEHOLDERS {
                                ui.horizontal(|ui| {
                                    if ui.link(RichText::new(ph).monospace()).clicked() {
                                        if let Some(FormItem::Text { text, .. }) = fu.item.and_then(|i| form.items.get_mut(i)) {
                                            text.push_str(ph);
                                        }
                                    }
                                    ui.weak(tr(meaning));
                                });
                            }
                        });
                    });
                });
                // Renaming keeps the pages that use the title block.
                if form.name != old_name && !form.name.trim().is_empty() && !names.contains(&form.name) {
                    for pg in prj.pages.iter_mut().filter(|pg| pg.title_block == old_name) {
                        pg.title_block = form.name.clone();
                    }
                    if prj.forms.default_title_block == old_name {
                        prj.forms.default_title_block = form.name.clone();
                    }
                    fu.form = form.name.clone();
                } else {
                    form.name = old_name;
                }
                if prj.forms.title_blocks[ci] != form {
                    prj.forms.title_blocks[ci] = form;
                }
            }
        }
        action
    }

    fn report_form_tab(&mut self, ui: &mut egui::Ui) -> Option<Action> {
        let mut action = None;
        let reports = self.report_list("");
        let fu = &mut self.forms_ui;
        let kind = *fu.report.get_or_insert(ReportKind::DeviceList.into());
        let kind_title = reports.iter().find(|(k, _)| *k == kind).map(|(_, t)| t.clone()).unwrap_or_else(|| kind.title());
        let schemes = forms::scheme_names(&self.session.prj, kind);
        if !schemes.contains(&fu.scheme) {
            fu.scheme.clear();
        }
        let (mut new_scheme, mut delete_scheme) = (false, false);
        ui.horizontal(|ui| {
            ui.label(tr("Report"));
            egui::ComboBox::from_id_salt("rfkind").selected_text(kind_title.clone()).width(240.0).show_ui(ui, |ui| {
                for (k, title) in &reports {
                    ui.selectable_value(&mut fu.report, Some(*k), title);
                }
            });
            ui.label(tr("Scheme"));
            let standard = tr("Standard form of the report");
            let current = if fu.scheme.is_empty() { standard.to_string() } else { fu.scheme.clone() };
            egui::ComboBox::from_id_salt("rfscheme").selected_text(current).width(220.0).show_ui(ui, |ui| {
                ui.selectable_value(&mut fu.scheme, String::new(), standard);
                for s in &schemes {
                    ui.selectable_value(&mut fu.scheme, s.clone(), s);
                }
            });
            new_scheme = icons::text_button(ui, Icon::Plus, tr("New scheme")).on_hover_text(tr("Named copy of this form, for report blocks")).clicked();
            delete_scheme = ui.add_enabled_ui(!fu.scheme.is_empty(), |ui| icons::text_button(ui, Icon::Delete, tr("Delete"))).inner.clicked();
            ui.separator();
            if icons::text_button(ui, Icon::Upload, tr("Import…")).clicked() {
                action = Some(Action::Import);
            }
            if icons::text_button(ui, Icon::Download, tr("Export…")).on_hover_text(tr("The project's own title blocks and report schemes")).clicked() {
                action = Some(Action::Export);
            }
        });
        if fu.report != Some(kind) {
            fu.scheme.clear();
            return action;
        }
        let Some(table) = self.session.report(kind) else { return action };
        let headers: Vec<&str> = table.header_keys();
        let titles: Vec<&str> = table.header_texts();
        let stored = if fu.scheme.is_empty() {
            self.session.prj.forms.reports.get(&kind).cloned()
        } else {
            self.session.prj.forms.schemes.iter().find(|s| s.kind == kind && s.name == fu.scheme).map(|s| s.form.clone())
        };
        let stored = stored.unwrap_or_default();
        let mut form = stored.clone();
        let mut moved = None;
        if new_scheme {
            let name = (1..).map(|i| tr_fmt!("Scheme {}", i)).find(|n| !schemes.contains(n)).unwrap_or_default();
            self.session.prj.legacy_mut().forms.schemes.push(forms::ReportScheme { name: name.clone(), kind, form: form.clone() });
            fu.scheme = name;
            return action;
        }
        if delete_scheme {
            let name = std::mem::take(&mut fu.scheme);
            self.session.prj.legacy_mut().forms.schemes.retain(|s| !(s.kind == kind && s.name == name));
            return action;
        }
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            egui::Grid::new("rform").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                if !fu.scheme.is_empty() {
                    ui.label(tr("Scheme name"));
                    let mut name = fu.scheme.clone();
                    let resp = ui.add(egui::TextEdit::singleline(&mut name).desired_width(320.0));
                    if resp.lost_focus() && name != fu.scheme && forms::rename_scheme(self.session.prj.legacy_mut(), kind, &fu.scheme, &name) {
                        fu.scheme = name.trim().to_string();
                    }
                    ui.end_row();
                }
                ui.label(tr("Page heading"));
                ui.add(egui::TextEdit::singleline(&mut form.title).hint_text(kind_title.clone()).desired_width(320.0));
                ui.end_row();
                rows_field(ui, &mut form, kind);
                ui.label(tr("Text size"));
                ui.add(egui::DragValue::new(&mut form.text_size).speed(0.05).range(0.0..=5.0).clamp_existing_to_range(false).suffix(" mm"))
                    .on_hover_text(tr("0 = fitted to the rows per page"));
                ui.end_row();
                ui.label(tr("Group column"));
                let first = tr_fmt!("{} (first column)", titles.first().copied().unwrap_or(""));
                let current = if form.group.is_empty() { first.clone() } else { title_of(&form.group, &headers, &titles).to_string() };
                egui::ComboBox::from_id_salt("rfgroup").selected_text(current).width(240.0).show_ui(ui, |ui| {
                    ui.selectable_value(&mut form.group, String::new(), first);
                    for (h, title) in headers.iter().zip(&titles).skip(1) {
                        ui.selectable_value(&mut form.group, h.to_string(), *title);
                    }
                })
                .response
                .on_hover_text(tr("Report blocks start new pages for every value of this column"));
                ui.end_row();
                ui.label("");
                ui.checkbox(&mut form.blank_repeats, tr("Leave repeated values of the first column blank"));
                ui.end_row();
                ui.label("");
                ui.checkbox(&mut form.shade_rows, tr("Shade every second row"));
                ui.end_row();
                ui.label("");
                let mut drawn = form.layout.is_some();
                if ui.checkbox(&mut drawn, tr("Own drawn form")).on_hover_text(tr("Draw the page yourself: graphics for every page and a row drawing repeated for every row; texts take the columns as placeholders")).changed() {
                    let width = openecraft_core::frame::of_page(&self.session.prj, self.session.page).area().width() - 17.0;
                    form.layout = drawn.then(|| forms::starting_layout(&headers, &titles, &table.widths, width));
                    fu.item = None;
                }
                ui.end_row();
                if openecraft_core::report_blocks::has_graphic(kind) && form.layout.is_none() {
                    ui.label("");
                    ui.checkbox(&mut form.graphic, tr("Graphical form"))
                        .on_hover_text(tr("Draws the strip with its terminals and jumpers, the cables with their cores, or the copper bars for the workshop, instead of a table; the columns of the form are not used"));
                    ui.end_row();
                }
            });
            ui.add_space(4.0);
            if let Some(layout) = &mut form.layout {
                let page = self.session.page.min(self.session.prj.pages.len().saturating_sub(1));
                super::form_layout_ui::layout_editor(ui, fu, &self.session.prj, page, layout, &table, &kind_title);
                ui.separator();
            }
            ui.columns(2, |cols| {
                moved = columns_editor(&mut cols[0], &mut form, &headers, &titles, &table.widths);
                filter_editor(&mut cols[1], &mut form, &headers, &titles);
                cols[1].add_space(8.0);
                sort_editor(&mut cols[1], &mut form, &headers, &titles);
            });
            ui.horizontal(|ui| {
                if ui.button(tr("Reset to standard")).clicked() {
                    form = ReportForm::default();
                }
                ui.weak(tr("Applies to report pages, the PDF and the print export."));
            });
        });
        let command = moved.and_then(|m| column_move(kind, &fu.scheme, &mut form, &table.headers, m));
        if form != stored {
            if !fu.scheme.is_empty() {
                if let Some(s) = self.session.prj.legacy_mut().forms.schemes.iter_mut().find(|s| s.kind == kind && s.name == fu.scheme) {
                    s.form = form;
                }
            } else if form == ReportForm::default() {
                self.session.prj.legacy_mut().forms.reports.remove(&kind);
            } else {
                self.session.prj.legacy_mut().forms.reports.insert(kind, form);
            }
        }
        if let Some(args) = command {
            self.named_step(&ui.ctx().clone(), "move_report_column", args);
        }
        action
    }
}

/// The rows per page of a report form: the default of the form being edited, as a
/// table or as its graphic; fixed for a graphic with a fixed number of rows.
fn rows_field(ui: &mut egui::Ui, form: &mut ReportForm, kind: ReportId) {
    ui.label(tr("Rows per page"));
    let graphic = form.graphic && form.layout.is_none() && openecraft_core::report_blocks::has_graphic(kind);
    let default_rows = openecraft_core::report_blocks::page_rows(kind, None, graphic);
    let fixed = openecraft_core::report_blocks::fixed_rows(kind, graphic);
    let mut rows = fixed.unwrap_or(if form.rows == 0 { default_rows } else { form.rows });
    if ui.add_enabled(fixed.is_none(), egui::DragValue::new(&mut rows).range(5..=80).clamp_existing_to_range(false)).changed() {
        form.rows = if rows == default_rows { 0 } else { rows };
    }
    ui.end_row();
}

/// Title of a column stored in a form (its key, or the name of an older file).
fn title_of<'a>(column: &'a str, headers: &[&str], titles: &[&'a str]) -> &'a str {
    headers.iter().position(|h| *h == column).map(|i| titles[i]).unwrap_or(column)
}

/// Shown columns in their order, then the hidden ones; with their widths. `headers`
/// are the keys stored in the form, `titles` what the user sees.
/// A column moved in the columns editor: the arguments of `move_report_column` for a built-in
/// report, so the step is typed. shortcut: the headers of a plugin's report are not known to a
/// command, so its `form` changes here with the rest of the form, until commands see the registry.
fn column_move(kind: ReportId, scheme: &str, form: &mut ReportForm, headers: &[Text], (column, before): (String, Option<String>)) -> Option<serde_json::Value> {
    if kind.builtin().is_some() {
        return Some(super::plugins_ui::move_args(serde_json::json!({ "kind": kind.as_str(), "scheme": scheme, "column": column }), before));
    }
    // The columns are the ones of the report: the move is not refused.
    let _ = forms::move_report_column(form, headers, &column, before.as_deref());
    None
}

/// The columns of a report form; returns a shown column to move (its header) and the one to
/// put it before, for `move_report_column`.
fn columns_editor(ui: &mut egui::Ui, form: &mut ReportForm, headers: &[&str], titles: &[&str], widths: &[f32]) -> Option<(String, Option<String>)> {
    ui.label(RichText::new(tr("Columns")).strong());
    let texts: Vec<Text> = headers.iter().map(|h| Text::Owned(h.to_string())).collect();
    let shown: Vec<usize> = forms::report_columns(Some(form), &texts);
    let mut order: Vec<(usize, bool)> = shown.iter().map(|&c| (c, true)).collect();
    order.extend((0..headers.len()).filter(|c| !shown.contains(c)).map(|c| (c, false)));
    let mut changed = false;
    // Only the shown columns keep an order: the hidden ones do not move.
    let n = shown.len();
    let mut step = None;
    for (pos, (c, on)) in order.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            if ui.add_enabled_ui(pos > 0 && pos < n, |ui| icons::button(ui, Icon::Upload, tr("Move up"))).inner.clicked() {
                step = Some((pos, true));
            }
            if ui.add_enabled_ui(pos + 1 < n, |ui| icons::button(ui, Icon::Download, tr("Move down"))).inner.clicked() {
                step = Some((pos, false));
            }
            let h = headers[*c];
            let mut w = form.widths.get(h).copied().unwrap_or(widths[*c]);
            if ui.add(egui::DragValue::new(&mut w).speed(0.05).range(0.1..=10.0).clamp_existing_to_range(false)).on_hover_text(tr("Relative column width")).changed() {
                if (w - widths[*c]).abs() < 0.001 {
                    form.widths.remove(h);
                } else {
                    form.widths.insert(h.to_string(), w);
                }
            }
            let title = |a: Anchor| match a {
                Anchor::Left => tr("Left"),
                Anchor::Center => tr("Centre"),
                Anchor::Right => tr("Right"),
            };
            let mut align = form.align.get(h).copied().unwrap_or(Anchor::Left);
            egui::ComboBox::from_id_salt(("rfalign", *c)).selected_text(title(align)).width(72.0).show_ui(ui, |ui| {
                for a in [Anchor::Left, Anchor::Center, Anchor::Right] {
                    ui.selectable_value(&mut align, a, title(a));
                }
            });
            if align != form.align.get(h).copied().unwrap_or(Anchor::Left) {
                if align == Anchor::Left {
                    form.align.remove(h);
                } else {
                    form.align.insert(h.to_string(), align);
                }
            }
            let mut total = form.totals.iter().any(|t| t == h);
            if ui.checkbox(&mut total, tr("Total")).on_hover_text(tr("Sums the column in a row below the last row of the report")).changed() {
                form.totals.retain(|t| t != h);
                if total {
                    form.totals.push(h.to_string());
                }
            }
            changed |= ui.checkbox(on, titles[*c]).changed();
        });
    }
    if let Some((column, before)) = step.and_then(|(pos, up)| openecraft_core::model::list_step(&shown, pos, up)) {
        return Some((headers[column].to_string(), before.map(|c| headers[c].to_string())));
    }
    if changed {
        let cols: Vec<usize> = order.iter().filter(|(_, on)| *on).map(|(c, _)| *c).collect();
        let all_in_order = cols.len() == headers.len() && cols.iter().enumerate().all(|(i, c)| i == *c);
        form.columns = if all_in_order || cols.is_empty() { Vec::new() } else { cols.iter().map(|&c| headers[c].to_string()).collect() };
    }
    None
}

fn column_combo(ui: &mut egui::Ui, id: (&str, usize), column: &mut String, headers: &[&str], titles: &[&str]) {
    let selected = title_of(column, headers, titles).to_string();
    egui::ComboBox::from_id_salt(id).selected_text(selected).width(160.0).show_ui(ui, |ui| {
        for (h, title) in headers.iter().zip(titles) {
            ui.selectable_value(column, h.to_string(), *title);
        }
    });
}

fn filter_editor(ui: &mut egui::Ui, form: &mut ReportForm, headers: &[&str], titles: &[&str]) {
    ui.label(RichText::new(tr("Filter")).strong()).on_hover_text(tr("Only rows that pass all filters are shown"));
    let mut remove = None;
    for (i, f) in form.filters.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            column_combo(ui, ("rffcol", i), &mut f.column, headers, titles);
            egui::ComboBox::from_id_salt(("rffop", i)).selected_text(f.op.title()).width(120.0).show_ui(ui, |ui| {
                for op in forms::FilterOp::ALL {
                    ui.selectable_value(&mut f.op, op, op.title());
                }
            });
            if f.op.has_value() {
                ui.add(egui::TextEdit::singleline(&mut f.value).desired_width(120.0));
            }
            if icons::button(ui, Icon::Delete, tr("Remove")).clicked() {
                remove = Some(i);
            }
        });
    }
    if let Some(i) = remove {
        form.filters.remove(i);
    }
    if icons::text_button(ui, Icon::Plus, tr("Add filter")).clicked() {
        form.filters.push(forms::RowFilter { column: headers.first().map(|h| h.to_string()).unwrap_or_default(), ..Default::default() });
    }
}

fn sort_editor(ui: &mut egui::Ui, form: &mut ReportForm, headers: &[&str], titles: &[&str]) {
    ui.label(RichText::new(tr("Sort order")).strong());
    let mut remove = None;
    for (i, k) in form.sort.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            column_combo(ui, ("rfscol", i), &mut k.column, headers, titles);
            ui.checkbox(&mut k.descending, tr("Descending"));
            if icons::button(ui, Icon::Delete, tr("Remove")).clicked() {
                remove = Some(i);
            }
        });
    }
    if let Some(i) = remove {
        form.sort.remove(i);
    }
    if icons::text_button(ui, Icon::Plus, tr("Add sort key")).clicked() {
        form.sort.push(forms::SortKey { column: headers.first().map(|h| h.to_string()).unwrap_or_default(), descending: false });
    }
}

/// Title block drawn with the values of the current page; with `edit` its items
/// can be picked and dragged.
fn preview(ui: &mut egui::Ui, fu: &mut FormsUi, prj: &openecraft_core::model::Project, page: usize, form: &mut Form, edit: bool) {
    let width = ui.available_width().clamp(400.0, 1400.0);
    let zoom = width / forms::AREA_W;
    let (resp, painter) = ui.allocate_painter(vec2(width, forms::AREA_H * zoom + 8.0), Sense::click_and_drag());
    let pal = Palette::new(ui.visuals().dark_mode);
    painter.rect_filled(resp.rect, 2.0, pal.paper);
    let origin = resp.rect.min + vec2(0.0, 4.0);
    if edit {
        pick(fu, &resp, ui, &mut form.items, origin, zoom);
    }
    load_pictures(ui.ctx(), fu, prj, &form.items);
    let mut d = EguiDraw { painter: &painter, origin, zoom, pal: &pal, force: None, mirror: None, textures: Some(&fu.textures), links: Vec::new() };
    forms::draw_at(&mut d, form, prj, page, p(0.0, 0.0), 1.0);
    image_outlines(&painter, &pal, &form.items, prj, origin, zoom);
    if let Some(item) = fu.item.and_then(|i| form.items.get(i)) {
        // Also when its condition hides it on this page.
        let ctx = forms::Context { logo: prj.info.logo.as_ref(), page_type: None, value: &|t| forms::fill(t, prj, page) };
        mark_selected(&painter, &pal, item, origin, zoom, &|s| forms::draw_items(s, std::slice::from_ref(item), p(0.0, 0.0), 1.0, &ctx));
    }
    if edit {
        draw_handles(ui, fu, &form.items, (&painter, &pal), (origin, zoom), resp.hover_pos());
    }
}

/// The stamp drawn across all pages by the state of the revision workflow.
fn stamp_editor(ui: &mut egui::Ui, prj: &mut openecraft_core::model::Project) {
    ui.weak(tr("A large text across every page, e.g. DRAFT while a revision is being prepared; texts take placeholders, empty: no stamp."));
    let s = &mut prj.forms.stamp;
    egui::Grid::new("stampgrid").num_columns(2).show(ui, |ui| {
        for (label, text) in [(tr("Draft"), &mut s.draft), (tr("In review"), &mut s.review), (tr("Approved"), &mut s.approved), (tr("Released"), &mut s.released)] {
            ui.label(label);
            ui.add(egui::TextEdit::singleline(text).desired_width(240.0));
            ui.end_row();
        }
        ui.label(tr("Size"));
        ui.add(egui::DragValue::new(&mut s.size).speed(0.5).range(0.0..=200.0).clamp_existing_to_range(false).suffix(" mm")).on_hover_text(tr("0 = fitted to the page"));
        ui.end_row();
        ui.label(tr("Angle"));
        ui.add(egui::DragValue::new(&mut s.angle).speed(1.0).range(-90.0..=90.0).clamp_existing_to_range(false).suffix(" °"));
        ui.end_row();
        ui.label(tr("Colour"));
        ui.color_edit_button_srgb(&mut s.color);
        ui.end_row();
    });
    let now = forms::stamp_text(prj).map(str::to_string).unwrap_or_else(|| tr("(none)").to_string());
    let s = &mut prj.forms.stamp;
    ui.horizontal(|ui| {
        if ui.button(tr("Suggested texts")).on_hover_text(tr("DRAFT, FOR APPROVAL and APPROVED in the current language; nothing once released")).clicked() {
            s.draft = tr("DRAFT").into();
            s.review = tr("FOR APPROVAL").into();
            s.approved = tr("APPROVED").into();
            s.released.clear();
        }
        ui.weak(tr_fmt!("Shown now: {}", now));
    });
}

/// Loads the textures of the pictures of `items` and of the project logo.
pub(super) fn load_pictures(ctx: &egui::Context, fu: &mut FormsUi, prj: &openecraft_core::model::Project, items: &[FormItem]) {
    let mut pics: Vec<Picture> = prj.info.logo.iter().cloned().collect();
    pics.extend(items.iter().filter_map(|it| match it {
        FormItem::Image { picture: Some(pic), .. } => Some(pic.clone()),
        _ => None,
    }));
    crate::editor::load_pictures(ctx, &mut fu.textures, &pics);
}

/// Outlines of the image elements that show nothing (project logo not set), so
/// that they can be found and picked.
pub(super) fn image_outlines(painter: &egui::Painter, pal: &Palette, items: &[FormItem], prj: &openecraft_core::model::Project, origin: egui::Pos2, zoom: f32) {
    for it in items {
        if let FormItem::Image { a, b, picture: None, .. } = it {
            if prj.info.logo.is_none() {
                let r = egui::Rect::from_two_pos(origin + vec2(a.x, a.y) * zoom, origin + vec2(b.x, b.y) * zoom);
                painter.rect_stroke(r, 0.0, Stroke::new(1.0, pal.frame), egui::StrokeKind::Inside);
                painter.text(r.center(), egui::Align2::CENTER_CENTER, tr("Project logo"), egui::FontId::proportional(11.0), pal.frame);
            }
        }
    }
}

/// Highlights the selected element: texts and lines drawn in the selection colour
/// (`draw`), images and QR codes by a frame.
pub(super) fn mark_selected(painter: &egui::Painter, pal: &Palette, item: &FormItem, origin: egui::Pos2, zoom: f32, draw: &dyn Fn(&mut EguiDraw)) {
    let at = |q: P| origin + vec2(q.x, q.y) * zoom;
    match item {
        FormItem::Image { .. } | FormItem::Qr { .. } => {
            let (a, b) = forms::items_bounds(std::slice::from_ref(item)).unwrap_or_default();
            painter.rect_stroke(egui::Rect::from_two_pos(at(a), at(b)), 0.0, Stroke::new(1.5, pal.selected), egui::StrokeKind::Outside);
        }
        _ => {
            let mut s = EguiDraw { painter, origin, zoom, pal, force: Some(Ink::Selected), mirror: None, textures: None, links: Vec::new() };
            draw(&mut s);
        }
    }
    if let FormItem::Text { pos, .. } = item {
        painter.circle_stroke(at(*pos), 3.0, Stroke::new(1.0, pal.selected));
    }
}

/// Buttons that add a line, rectangle, text (`text`) or label around `mid`; returns
/// the index of the new element.
pub(super) fn add_buttons(ui: &mut egui::Ui, items: &mut Vec<FormItem>, mid: P, text: &str) -> Option<usize> {
    let mut added = None;
    ui.horizontal_wrapped(|ui| {
        let new = [
            (tr("➕ Line"), FormItem::line(mid - p(20.0, 0.0), mid + p(20.0, 0.0), 0.25)),
            (tr("➕ Rectangle"), FormItem::rect(mid - p(20.0, 8.0), mid + p(20.0, 8.0), 0.25, false)),
            (tr("➕ Text"), FormItem::text(mid, text, 2.5, Anchor::Left)),
            (tr("➕ Label"), FormItem::label(mid, "Label", 1.6, 0.0)),
            (tr("➕ Image"), FormItem::image(mid - p(15.0, 8.0), mid + p(15.0, 8.0), None)),
            (tr("➕ QR code"), FormItem::qr(mid - p(10.0, 10.0), 20.0, "{project} {page}")),
        ];
        for (label, item) in new {
            if ui.button(label).clicked() {
                items.push(item);
                added = Some(items.len() - 1);
            }
        }
    });
    added
}

/// The elements as a list; returns the one clicked.
pub(super) fn item_list(ui: &mut egui::Ui, id: &str, items: &[FormItem], selected: Option<usize>) -> Option<usize> {
    let mut clicked = None;
    egui::ScrollArea::vertical().id_salt(id).max_height(220.0).show(ui, |ui| {
        for (i, it) in items.iter().enumerate() {
            let summary = match it {
                FormItem::Text { text, .. } | FormItem::Qr { text, .. } => format!("{}: {text}", it.kind_name()),
                FormItem::Line { a, b, .. } | FormItem::Rect { a, b, .. } | FormItem::Image { a, b, .. } => format!("{}: {:.1},{:.1} – {:.1},{:.1}", it.kind_name(), a.x, a.y, b.x, b.y),
            };
            if ui.selectable_label(selected == Some(i), summary).clicked() {
                clicked = Some(i);
            }
        }
    });
    clicked
}

/// Properties of the selected element.
pub(super) fn item_properties(ui: &mut egui::Ui, fu: &mut FormsUi, items: &mut Vec<FormItem>) {
    let Some(i) = fu.item.filter(|i| *i < items.len()) else {
        ui.weak(tr("Select an element in the list or the drawing."));
        return;
    };
    if let (Some(pic), FormItem::Image { picture, .. }) = (fu.picture.take(), &mut items[i]) {
        *picture = Some(pic);
    }
    let mut delete = false;
    let mut duplicate = false;
    let pt = |ui: &mut egui::Ui, label: &str, q: &mut P| {
        ui.label(label);
        ui.horizontal(|ui| {
            // Not limited to the area: a form may reach beyond it (e.g. a cover page).
            ui.add(egui::DragValue::new(&mut q.x).speed(0.5).prefix("x "));
            ui.add(egui::DragValue::new(&mut q.y).speed(0.5).prefix("y "));
        });
        ui.end_row();
    };
    ui.label(RichText::new(items[i].kind_name()).strong());
    egui::Grid::new("tbitem").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
        size_rows(ui, &mut items[i]);
        match &mut items[i] {
        FormItem::Line { a, b, width, color, dashed, .. } => {
            pt(ui, tr("Start"), a);
            pt(ui, tr("End"), b);
            ui.label(tr("Line width"));
            ui.add(egui::DragValue::new(width).speed(0.05).range(0.05..=2.0).clamp_existing_to_range(false).suffix(" mm"));
            ui.end_row();
            color_row(ui, color);
            ui.label(tr("Dashed"));
            ui.checkbox(dashed, "");
            ui.end_row();
        }
        FormItem::Rect { a, b, width, fill, color, dashed, .. } => {
            pt(ui, tr("Corner"), a);
            pt(ui, tr("Corner"), b);
            ui.label(tr("Line width"));
            ui.add(egui::DragValue::new(width).speed(0.05).range(0.0..=2.0).clamp_existing_to_range(false).suffix(" mm"));
            ui.end_row();
            ui.label(tr("Filled"));
            ui.checkbox(fill, "");
            ui.end_row();
            color_row(ui, color);
            ui.label(tr("Dashed"));
            ui.checkbox(dashed, "");
            ui.end_row();
        }
        FormItem::Qr { a, size, text, .. } => {
            ui.label(tr("Text"));
            ui.add(egui::TextEdit::multiline(text).desired_rows(2).desired_width(220.0)).on_hover_text(tr("Placeholders are filled, e.g. a link with {project} and {page}"));
            ui.end_row();
            pt(ui, tr("Corner"), a);
            ui.label(tr("Size"));
            ui.add(egui::DragValue::new(size).speed(0.5).range(5.0..=200.0).clamp_existing_to_range(false).suffix(" mm"));
            ui.end_row();
        }
        FormItem::Text { pos, text, size, anchor, label, max_width, width_factor, bold, italic, angle, color, .. } => {
            ui.label(tr("Text"));
            ui.add(egui::TextEdit::multiline(text).desired_rows(2).desired_width(220.0));
            ui.end_row();
            pt(ui, tr("Position"), pos);
            ui.label(tr("Size"));
            ui.add(egui::DragValue::new(size).speed(0.1).range(0.8..=20.0).clamp_existing_to_range(false).suffix(" mm"));
            ui.end_row();
            ui.label(tr("Alignment"));
            ui.horizontal(|ui| {
                ui.selectable_value(anchor, Anchor::Left, tr("Left"));
                ui.selectable_value(anchor, Anchor::Center, tr("Centre"));
                ui.selectable_value(anchor, Anchor::Right, tr("Right"));
            });
            ui.end_row();
            ui.label(tr("Style"));
            ui.horizontal(|ui| {
                ui.selectable_value(label, false, tr("Value"));
                ui.selectable_value(label, true, tr("Label (grey)"));
            });
            ui.end_row();
            ui.label(tr("Max. width"));
            ui.add(egui::DragValue::new(max_width).speed(0.5).range(0.0..=f32::INFINITY).clamp_existing_to_range(false).suffix(" mm"))
                .on_hover_text(tr("Longer values are drawn smaller (0 = no limit)"));
            ui.end_row();
            ui.label(tr("Width factor"));
            ui.add(egui::DragValue::new(width_factor).range(openecraft_core::model::WIDTH_FACTOR).clamp_existing_to_range(false).speed(0.01).max_decimals(2))
                .on_hover_text(tr("Width of the letters to their usual width (0.8: narrow lettering)"));
            ui.end_row();
            ui.label(tr("Font"));
            ui.horizontal(|ui| {
                ui.checkbox(bold, tr("Bold"));
                ui.checkbox(italic, tr("Italic"));
            });
            ui.end_row();
            ui.label(tr("Angle"));
            ui.add(egui::DragValue::new(angle).speed(1.0).range(-360.0..=360.0).clamp_existing_to_range(false).suffix(" °")).on_hover_text(tr("Counter-clockwise, e.g. 90 for texts running upwards"));
            ui.end_row();
            color_row(ui, color);
        }
        FormItem::Image { a, b, picture, .. } => {
            pt(ui, tr("Corner"), a);
            pt(ui, tr("Corner"), b);
            ui.label(tr("Picture"));
            ui.vertical(|ui| {
                // Choosing "Own picture" asks for the file; it stays the project logo until one is chosen.
                let mut own = picture.is_some();
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut own, false, tr("Project logo")).on_hover_text(tr("The logo of the project properties, e.g. the customer's"));
                    ui.selectable_value(&mut own, true, tr("Own picture")).on_hover_text(tr("A picture kept in the form, e.g. the company logo"));
                });
                if !own {
                    *picture = None;
                }
                if let Some(pic) = picture {
                    ui.weak(&pic.file.name);
                }
                let choose = own && picture.is_none();
                if ui.button(tr("Choose image…")).clicked() || choose {
                    fu.choose_picture = true;
                }
            });
            ui.end_row();
            ui.label("");
            ui.weak(tr("Fitted into the rectangle keeping its aspect ratio (PNG, JPEG)"));
            ui.end_row();
        }
        }
    });
    show_editor(ui, items[i].show_mut());
    ui.horizontal(|ui| {
        duplicate = ui.button(tr("Duplicate")).clicked();
        delete = icons::text_button(ui, Icon::Delete, tr("Delete")).clicked();
    });
    if duplicate {
        let mut copy = items[i].clone();
        copy.translate(p(2.0, 2.0));
        items.push(copy);
        fu.item = Some(items.len() - 1);
    }
    if delete {
        items.remove(i);
        fu.item = None;
    }
}

/// Own colour of an element instead of the frame or text colour.
fn color_row(ui: &mut egui::Ui, color: &mut Option<[u8; 3]>) {
    ui.label(tr("Colour"));
    ui.horizontal(|ui| {
        let mut own = color.is_some();
        if ui.checkbox(&mut own, tr("Own colour")).changed() {
            *color = own.then_some([200, 30, 30]);
        }
        if let Some(c) = color {
            ui.color_edit_button_srgb(c);
        }
    });
    ui.end_row();
}

/// A placeholder that is empty for the rows of a revision table without revision.
const FILLED_EXAMPLE: &str = "{rev.2.name}";

/// Where an element is drawn: only when a text is not empty, only on some page types.
fn show_editor(ui: &mut egui::Ui, show: &mut forms::Show) {
    egui::CollapsingHeader::new(tr("Shown")).id_salt("itemshow").default_open(!show.is_always()).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(tr("Only when filled"));
            ui.add(egui::TextEdit::singleline(&mut show.filled).hint_text(FILLED_EXAMPLE).desired_width(160.0))
                .on_hover_text(tr("The element is drawn only when this text with its placeholders is not empty, e.g. the rows of a revision table"));
        });
        ui.label(tr("Only on pages of these types (none ticked: on all)"));
        ui.horizontal_wrapped(|ui| {
            for (key, title) in forms::PAGE_TYPES {
                let mut on = show.page_types.iter().any(|t| t == key);
                if ui.checkbox(&mut on, tr(title)).changed() {
                    show.page_types.retain(|t| t != key);
                    if on {
                        show.page_types.push(key.to_string());
                    }
                }
            }
        });
    });
}

/// The grips and the turning handle of the selected element (screen; `origin`: screen
/// position of the items' origin).
fn handles(fu: &FormsUi, items: &[FormItem], (origin, zoom): (Pos2, f32)) -> Handles {
    let Some(item) = fu.item.and_then(|i| items.get(i)) else { return Handles::default() };
    let mut turn = form_grips::turn_handle(item);
    // While turning it turns about where it started.
    if let (Some((t, _)), Some((_, base))) = (&fu.turning, turn) {
        turn = Some((t.pivot, base));
    }
    Handles::new(form_grips::grips(item), turn, 0.0, |q| origin + vec2(q.x, q.y) * zoom)
}

/// Draws the grips and the turning handle of the selected element, the one under the
/// pointer `hover` or dragged filled and larger, and sets the pointer.
pub(super) fn draw_handles(ui: &egui::Ui, fu: &FormsUi, items: &[FormItem], (painter, pal): (&egui::Painter, &Palette), at: (Pos2, f32), hover: Option<Pos2>) {
    let h = handles(fu, items, at);
    let dragging = fu.grip.as_ref().map(|(g, _)| Handle::Grip(g.grip)).or(fu.turning.as_ref().map(|_| Handle::Turn));
    let hover_handle = hover.filter(|_| fu.drag.is_none() && dragging.is_none()).and_then(|s| h.hit(s));
    h.cursor(ui.ctx(), hover_handle, dragging);
    let turning = fu.turning.as_ref().zip(hover).map(|((_, t), s)| (s, t.deg));
    h.draw(painter, (pal.selected, pal.paper), dragging.or(hover_handle), turning);
}

/// Width and height of a rectangle or image and the length of a line, typed to change
/// them.
fn size_rows(ui: &mut egui::Ui, item: &mut FormItem) {
    let size = |ui: &mut egui::Ui, v: &mut f32| ui.add(egui::DragValue::new(v).range(0.01..=2000.0).clamp_existing_to_range(false).speed(0.5).suffix(" mm")).changed();
    if let FormItem::Line { a, b, .. } = item {
        let mut l = a.dist(*b);
        ui.label(tr("Length"));
        if size(ui, &mut l) {
            form_grips::set_length(item, l);
        }
        ui.end_row();
        return;
    }
    let Some(r) = form_grips::rect(item).filter(|_| !matches!(item, FormItem::Qr { .. })) else { return };
    let (mut w, mut h) = (r.width(), r.height());
    ui.label(tr("Width"));
    let cw = size(ui, &mut w);
    ui.end_row();
    ui.label(tr("Height"));
    let ch = size(ui, &mut h);
    ui.end_row();
    if cw || ch {
        form_grips::set_size(item, w, h);
    }
}

/// Picking and dragging in the editable preview (`origin`: screen position of the
/// items' origin): the turning handle and the grips of the selected element, else the
/// element under the pointer, dragged to move it.
pub(super) fn pick(fu: &mut FormsUi, resp: &egui::Response, ui: &egui::Ui, items: &mut [FormItem], origin: egui::Pos2, zoom: f32) {
    let to_mm = |s: egui::Pos2| p((s.x - origin.x) / zoom, (s.y - origin.y) / zoom);
    let tol = 6.0 / zoom;
    let nearest = |items: &[FormItem], q: P| {
        items
            .iter()
            .enumerate()
            .map(|(i, it)| (i, it.distance(q)))
            .filter(|(_, d)| *d <= tol)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    };
    if resp.drag_started_by(PointerButton::Primary) {
        if let Some(s) = ui.input(|i| i.pointer.press_origin()) {
            let q = to_mm(s);
            match (fu.item.filter(|i| *i < items.len()), handles(fu, items, (origin, zoom)).hit(s)) {
                (Some(i), Some(Handle::Turn)) => fu.turning = form_grips::start_turn(&items[i]).map(|t| (t.clone(), Turn::new(t.pivot, q))),
                (Some(i), Some(Handle::Grip(g))) => fu.grip = form_grips::grab(&items[i], g).map(|g| (g, None)),
                _ => {
                    fu.item = nearest(items, q);
                    fu.drag = fu.item.map(|_| openecraft_core::symlib::snap(q, 0.5));
                }
            }
        }
    }
    if let (Some(i), Some(q)) = (fu.item.filter(|i| *i < items.len()), resp.interact_pointer_pos().map(to_mm)) {
        if let Some((g, last)) = &mut fu.grip {
            let at = openecraft_core::symlib::snap(q, 0.5);
            if *last != Some(at) {
                form_grips::drag(&mut items[i], g, at);
                *last = Some(at);
            }
        }
        if let Some((t, turn)) = &mut fu.turning {
            if let Some(deg) = turn.to(ui.input(|i| i.modifiers.alt), t.pivot, q) {
                form_grips::turn(&mut items[i], t, deg);
            }
        }
    }
    if let (Some(last), Some(i), Some(q)) = (fu.drag, fu.item, resp.interact_pointer_pos().map(to_mm)) {
        let q = openecraft_core::symlib::snap(q, 0.5);
        let d = q - last;
        if (d.x != 0.0 || d.y != 0.0) && i < items.len() {
            items[i].translate(d);
            fu.drag = Some(q);
        }
    }
    if resp.drag_stopped() {
        fu.drag = None;
        fu.grip = None;
        fu.turning = None;
    }
    if resp.clicked_by(PointerButton::Primary) {
        if let Some(q) = resp.interact_pointer_pos().map(to_mm) {
            fu.item = nearest(items, q);
        }
    }
}

#[cfg(test)]
mod tests;
