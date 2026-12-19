use openecraft_ui::icons::{self, Icon};
use openecraft_i18n::{tr, tr_fmt};
use super::App;
use crate::editor::Tool;
use openecraft_core::geom::p;
use openecraft_core::letter_codes;
use crate::io::Purpose;
use openecraft_core::symbols::Prim;
use openecraft_core::symlib::{self, SymbolLibrary, UserPin, UserSymbol};
use egui::RichText;
pub(crate) use openecraft_panes::app::symbol_editor::*;

impl App {
    #[allow(clippy::too_many_lines)]
    pub(super) fn symbol_editor_pane(&mut self, ui: &mut egui::Ui) {
        let ctx = &ui.ctx().clone();
        let mut action = None;
        let (prj, se): (&openecraft_core::model::Project, _) = (&self.session.prj, &mut self.symed);
        let mut written = None;
        let state = self.session.history.state();
        if se.usage.as_ref().is_none_or(|(at, _)| *at != state) {
            se.usage = Some((state, std::sync::Arc::new(symlib::usage_counts(prj))));
        }
        let counts = se.usage.as_ref().map(|(_, c)| c.clone()).unwrap_or_default();
        // A built-in symbol stays selected while the pages use it.
        let builtin_sel = se.sel.as_deref().filter(|k| !prj.symbols.iter().any(|u| &u.key == k) && counts.get(*k).is_some_and(|n| *n > 0)).and_then(symbols::builtin);
        if builtin_sel.is_none() && se.sel.as_ref().map(|k| !prj.symbols.iter().any(|u| &u.key == k)).unwrap_or(true) {
            se.sel = prj.symbols.first().map(|u| u.key.clone());
            se.hit = None;
        }
        ui.scope(|ui| {
            // The properties sit in a side panel the user resizes (egui remembers its width); the canvas takes the
            // room that is left, in width and height.
            let selected = se.sel.as_ref().and_then(|k| prj.symbols.iter().position(|u| &u.key == k));
            let mut edited = selected.map(|si| prj.symbols[si].clone());
            if let (Some(si), Some(u)) = (selected, edited.as_mut()) {
                let (min, default, _) = PROPS_WIDTH;
                let max = props_max(ui.available_width(), ui.spacing().item_spacing.x);
                let panel = egui::Panel::right("symbol_editor_props").resizable(true).default_size(default).size_range(min..=max).show(ui, |ui| {
                    let usage = symlib::usage(prj, &prj.symbols[si].key);
                    egui::ScrollArea::vertical().id_salt("symprops").show(ui, |ui| {
                        symbol_properties(ui, prj, u);
                        ui.separator();
                        if let Some(a) = element_properties(ui, prj, se, u) {
                            action = Some(a);
                        }
                        ui.separator();
                        for msg in symlib::problems(u) {
                            ui.colored_label(crate::style::lock(), format!("⚠ {msg}"));
                        }
                        ui.label(tr_fmt!("Placed {}× in the project", usage));
                        ui.horizontal_wrapped(|ui| {
                            if ui.add_enabled_ui(symlib::problems(u).is_empty(), |ui| icons::text_button(ui, Icon::Markup, tr("Place in schematic"))).inner.clicked() {
                                action = Some(Action::Place(u.key.clone()));
                            }
                            if ui.button(tr("Duplicate")).clicked() {
                                action = Some(Action::Duplicate(si, prj.symbols[si].key.clone()));
                            }
                            let del = ui.add_enabled_ui(usage == 0, |ui| icons::text_button(ui, Icon::Delete, tr("Delete"))).inner.on_disabled_hover_text(tr("The symbol is placed in the project"));
                            if del.clicked() {
                                action = Some(Action::Delete(si, prj.symbols[si].key.clone()));
                            }
                        });
                    });
                });
                se.props = panel.response.rect;
            } else if let Some(def) = builtin_sel {
                if se.copy_of.as_ref().is_none_or(|(k, ..)| k != def.key) {
                    let copy = symlib::from_def(def, &prj.symbols);
                    se.copy_of = Some((def.key.to_string(), copy.name, copy.library));
                }
                let (min, default, _) = PROPS_WIDTH;
                let max = props_max(ui.available_width(), ui.spacing().item_spacing.x);
                let panel = egui::Panel::right("symbol_editor_props").resizable(true).default_size(default).size_range(min..=max).show(ui, |ui| {
                    ui.label(RichText::new(tr(def.name)).strong());
                    ui.weak(def.key);
                    openecraft_canvas::editor::symbol_icon(ui, prj, def.key, egui::vec2(160.0, 120.0));
                    ui.label(tr("Built-in symbol: read only. Copy it into the project to change it."));
                    ui.label(tr_fmt!("Placed {}× in the project", counts.get(def.key).copied().unwrap_or(0)));
                    let copies: Vec<&str> = prj.symbols.iter().filter(|u| u.based_on == def.key).map(|u| u.name.as_str()).collect();
                    if !copies.is_empty() {
                        ui.label(tr_fmt!("Project copies: {}", copies.join(", ")));
                    }
                    ui.separator();
                    ui.horizontal_wrapped(|ui| {
                        if icons::text_button(ui, Icon::SymbolEditor, tr("Edit")).on_hover_text(tr("Copies the built-in symbol into the project to change it")).clicked() {
                            se.ask_edit = true;
                        }
                        if icons::text_button(ui, Icon::Markup, tr("Place in schematic")).clicked() {
                            action = Some(Action::Place(def.key.to_string()));
                        }
                    });
                });
                se.props = panel.response.rect;
                if se.ask_edit {
                    let placed = counts.get(def.key).copied().unwrap_or(0);
                    let mut answer = None;
                    egui::Modal::new(egui::Id::unique("symed_edit_builtin")).show(ui.ctx(), |ui| {
                        ui.set_width(420.0);
                        ui.label(RichText::new(tr_fmt!("Edit {}", tr(def.name))).strong());
                        ui.label(tr_fmt!("The symbol is placed {}× in the project. Should these placements use the copy, so that your changes show on them?", placed));
                        ui.add_space(6.0);
                        // The library of the copy is the one of new symbols; its properties change it.
                        if let Some((_, name, _)) = se.copy_of.as_mut() {
                            ui.horizontal(|ui| {
                                ui.label(tr("Name"));
                                ui.text_edit_singleline(name);
                            });
                        }
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            if ui.button(tr_fmt!("Yes, all {}", placed)).clicked() {
                                answer = Some(Some(true));
                            }
                            if ui.button(tr("No, new symbol only")).clicked() {
                                answer = Some(Some(false));
                            }
                            if ui.button(tr("Cancel")).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                answer = Some(None);
                            }
                        });
                    });
                    if let Some(all) = answer {
                        se.ask_edit = false;
                        let mut u = symlib::from_def(def, &prj.symbols);
                        if let Some((_, name, _)) = se.copy_of.as_ref().filter(|(_, n, _)| !n.trim().is_empty()) {
                            u.name = name.trim().to_string();
                            u.key = symlib::new_key(&prj.symbols, &u.name);
                        }
                        if u.class.is_empty() {
                            u.class = letter_codes::class_of_symbol(def).unwrap_or_default().to_string();
                        }
                        match all {
                            Some(true) => action = Some(Action::EditBuiltin(Box::new(u))),
                            Some(false) => action = Some(Action::Add("copy_builtin_symbol", Box::new(u))),
                            None => {}
                        }
                    }
                }
            }
            ui.allocate_ui_with_layout(ui.available_size(), egui::Layout::left_to_right(egui::Align::Min), |ui| {
                // ------------------------------------------------ symbol list
                let list = ui.vertical(|ui| {
                    ui.set_width(ui.available_width().min(LIST_WIDTH));
                    ui.horizontal_wrapped(|ui| {
                        if icons::text_button(ui, Icon::Plus, tr("New")).clicked() {
                            let mut u = UserSymbol::default();
                            u.key = symlib::new_key(&prj.symbols, &u.name);
                            u.prims.push(Prim::Poly { pts: vec![p(-4.0, -4.0), p(4.0, -4.0), p(4.0, 4.0), p(-4.0, 4.0)], closed: true, fill: false });
                            u.pins = vec![UserPin { pos: p(0.0, -8.0), label: "1".into(), internal: false }, UserPin { pos: p(0.0, 8.0), label: "2".into(), internal: false }];
                            u.prims.push(Prim::Line { a: p(0.0, -8.0), b: p(0.0, -4.0), dashed: false });
                            u.prims.push(Prim::Line { a: p(0.0, 4.0), b: p(0.0, 8.0), dashed: false });
                            action = Some(Action::Add("new_user_symbol", Box::new(u)));
                        }
                        // Stays open while the search is used; the search has the focus when it opens.
                        let search_id = egui::Id::unique("symed_copy_search");
                        let config = egui::containers::menu::MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
                        let (copy, _) = egui::containers::menu::MenuButton::new(tr("Copy built-in…")).config(config).ui(ui, |ui| {
                            ui.add(egui::TextEdit::singleline(&mut se.copy_query).id(search_id).hint_text(tr("Search (* and ? as placeholders)…")).desired_width(280.0).min_size(egui::vec2(280.0, 28.0)).align(egui::Align2::LEFT_CENTER));
                            let searching = !se.copy_query.trim().is_empty();
                            let nodes = se.copy_tree();
                            // As high as the tree up to 480 px: the popup's room would cut it to a few rows.
                            egui::ScrollArea::vertical().max_height(480.0).min_scrolled_height(360.0).show(ui, |ui| {
                                if nodes.is_empty() {
                                    ui.weak(tr("No symbol found"));
                                }
                                for node in nodes.iter() {
                                    if let Some(def) = copy_node(ui, node, &[], searching) {
                                        let mut u = symlib::from_def(def, &prj.symbols);
                                        if u.class.is_empty() {
                                            u.class = letter_codes::class_of_symbol(def).unwrap_or_default().to_string();
                                        }
                                        action = Some(Action::Add("copy_builtin_symbol", Box::new(u)));
                                        ui.close();
                                    }
                                }
                            });
                        });
                        if copy.clicked() {
                            ui.memory_mut(|m| m.request_focus(search_id));
                        }
                        if icons::text_button(ui, Icon::Image, tr("From image…")).on_hover_text(tr("New symbol showing a picture (PNG, JPEG) or an SVG drawing, named after the file; its connection points are added afterwards")).clicked() {
                            action = Some(Action::FromImage);
                        }
                    });
                    ui.horizontal(|ui| {
                        if icons::text_button(ui, Icon::Upload, tr("Import…")).on_hover_text(tr("Merge a symbol library file")).clicked() {
                            action = Some(Action::Import);
                        }
                        if ui.add_enabled_ui(!prj.symbols.is_empty(), |ui| icons::text_button(ui, Icon::Download, tr("Export…"))).inner.on_hover_text(tr("All user symbols as library file")).clicked() {
                            action = Some(Action::Export);
                        }
                    });
                    ui.separator();
                    openecraft_ui::ui_kit::segmented_tabs(ui, "symlist_filter", &UsageFilter::ALL.map(|(f, t)| (f, tr(t))), &mut se.filter);
                    egui::ScrollArea::vertical().id_salt("symlist").max_height(420.0).show(ui, |ui| {
                        let groups = list_groups(prj, &counts, se.filter);
                        let mut pick = None;
                        for (group, rows) in &groups {
                            ui.label(RichText::new(group).strong());
                            for r in rows {
                                let text = if r.count > 0 { format!("{}  ({}×)", r.name, r.count) } else { r.name.clone() };
                                let text = if r.builtin { RichText::new(text).italics() } else { RichText::new(text) };
                                let row = ui.selectable_label(se.sel.as_ref() == Some(&r.key), text);
                                let row = if r.builtin {
                                    row.on_hover_text(tr("Built-in symbol: read only. Copy it into the project to change it."))
                                } else if let Some(d) = symbols::builtin(&r.based_on) {
                                    row.on_hover_text(tr_fmt!("Based on the built-in symbol {} ({})", tr(d.name), d.key))
                                } else {
                                    row
                                };
                                if row.clicked() {
                                    pick = Some(r.key.clone());
                                }
                            }
                        }
                        if let Some(k) = pick {
                            se.sel = Some(k);
                            se.hit = None;
                            se.start = None;
                        }
                        if groups.is_empty() {
                            ui.weak(match se.filter {
                                UsageFilter::All => tr("No user symbols yet. Create one or copy a built-in symbol."),
                                UsageFilter::Used => tr("No symbol is placed in the project"),
                                UsageFilter::Unused => tr("Every symbol of the project is placed"),
                            });
                        }
                    });
                });
                se.list = list.response.rect;
                ui.separator();
                if let Some(u) = edited.as_mut() {
                    ui.vertical(|ui| {
                        ui.horizontal_wrapped(|ui| {
                            for (t, label, tip) in SymTool::ALL {
                                if ui.selectable_label(se.tool == t, tr(label)).on_hover_text(tr(tip)).clicked() {
                                    se.set_tool(t);
                                }
                            }
                        });
                        if se.tool == SymTool::Text {
                            ui.horizontal(|ui| {
                                ui.label(tr("Text"));
                                ui.text_edit_singleline(&mut se.text);
                            });
                        }
                        let reserve = ui.text_style_height(&egui::TextStyle::Body) + ui.spacing().item_spacing.y;
                        canvas(ui, se, u, canvas_size(ui.available_size(), reserve));
                        // One line whatever the width, so that the room kept for it is the room it takes.
                        let hint = tr("Wheel: zoom · right click: cancel · graphics snap to 0.5 mm, connection points to the 4 mm grid");
                        ui.add(egui::Label::new(RichText::new(hint).weak()).truncate()).on_hover_text(hint);
                    });
                }
            });
            if let (Some(si), Some(edited)) = (selected, edited) {
                if !same_symbol(&edited, &prj.symbols[si]) {
                    written = Some((si, edited));
                }
            }
        });
        // Typing and dragging in the symbol: an edit that stays open until the gesture ends.
        if let Some((si, edited)) = written {
            if let Err(e) = open_symbol(&mut self.session, si, edited) {
                self.notify_error(ctx, e);
            }
        }
        match action {
            Some(Action::Import) => self.io.open(ctx, Purpose::Symbols),
            Some(Action::Export) => {
                let lib = SymbolLibrary { symbols: self.session.prj.symbols.to_vec() };
                let json = serde_json::to_string_pretty(&lib).unwrap_or_default();
                self.export(ctx, "symbols.json".into(), (tr("OpenECraft symbol library"), "json"), json);
            }
            Some(Action::Place(key)) => {
                if let Some((key, name)) = self.session.prj.symbol(&key).map(|def| (def.key, def.name)) {
                    self.set_workspace(super::Workspace::Schematic);
                    self.editor.set_tool(Tool::Place(key));
                    self.notify(ctx, tr_fmt!("Click into the page to place {}", tr(name)));
                }
            }
            Some(Action::Duplicate(index, key)) => self.symbol_step(ctx, Step::Copy { index, key }),
            Some(Action::Delete(index, key)) => self.symbol_step(ctx, Step::Remove { index, key }),
            Some(Action::Add(command, symbol)) => self.symbol_step(ctx, Step::Add { command, symbol }),
            Some(Action::EditBuiltin(symbol)) => self.symbol_step(ctx, Step::EditBuiltin { symbol }),
            Some(Action::FallbackImage) => {
                // The picture is chosen later (on the web while the page goes on): the target is the one of now.
                self.symed.picture_target = self.session.prj.symbols.iter().find(|u| Some(&u.key) == self.symed.sel.as_ref()).and_then(|u| self.symed.selected(u).map(|i| (u.key.clone(), i)));
                self.io.open(ctx, Purpose::SymbolPicture);
            }
            Some(Action::FromImage) => self.io.open(ctx, Purpose::SymbolImage),
            Some(Action::EditFormat(key)) => self.open_format(&key),
            None => {}
        }
    }

    /// Runs a step of the symbol library as one undo step and selects what it shows; a refused step changes nothing and
    /// says why.
    pub(super) fn symbol_step(&mut self, ctx: &egui::Context, step: Step) {
        let removing = matches!(step, Step::Remove { .. });
        match run_step(&mut self.session, step) {
            Ok(Some(key)) => self.symed.sel = Some(key),
            Ok(None) if removing => (self.symed.sel, self.symed.hit) = (None, None),
            Ok(None) => {}
            Err(e) => self.notify_error(ctx, e),
        }
    }

    /// Makes the bitmap `file` the fallback image of the part picture that was selected when the dialog was opened
    /// (`SymbolEditor::picture_target`); a picture gone meanwhile is refused and said.
    pub(super) fn symbol_picture_loaded(&mut self, ctx: &egui::Context, file: openecraft_core::document::Document) {
        let Some((key, prim)) = self.symed.picture_target.take() else {
            return self.notify_error(ctx, tr("The part picture is no longer in the symbol"));
        };
        self.symbol_step(ctx, Step::PartPicture { key, prim, file });
    }

    /// Adds a symbol showing the picture or SVG drawing `file`, named after it, and
    /// selects it, shown whole; its connection points are added in the symbol editor.
    pub(super) fn symbol_image_loaded(&mut self, ctx: &egui::Context, file: &str, bytes: &[u8]) {
        let name = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
        match openecraft_core::symbol_image::symbol(&self.session.prj.symbols, name, file, bytes, openecraft_core::symbol_image::WIDTH, None, Vec::new()) {
            Ok(u) => {
                let shown = u.clone();
                self.symbol_step(ctx, Step::Add { command: "create_symbol_from_image", symbol: Box::new(u) });
                if self.symed.sel.as_ref() == Some(&shown.key) {
                    self.symed.fit_pending = true;
                }
            }
            Err(e) => self.notify_error(ctx, e),
        }
    }
}

#[cfg(test)]
mod tests;
