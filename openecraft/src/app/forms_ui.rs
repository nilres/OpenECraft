use openecraft_ui::icons::{self, Icon};
use openecraft_i18n::{tr, tr_fmt};
use super::App;
use openecraft_core::forms::{self, Form, FormItem, FormLibrary, ReportForm};
use openecraft_core::geom::p;
use crate::io::Purpose;
use openecraft_core::model::{ReportId, ReportKind};
use openecraft_core::params::Text;
use egui::RichText;
pub(crate) use openecraft_panes::app::forms_ui::*;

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
#[cfg(test)]
mod tests;
