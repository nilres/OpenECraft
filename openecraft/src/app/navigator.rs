use super::*;
use openecraft_core::forms::ReportRoot;
use openecraft_panes::app::view_filter_ui::Ask;
pub(crate) use openecraft_panes::app::navigator::*;

impl App {
    /// One navigator tab (a docked pane).
    #[allow(clippy::too_many_lines)]
    pub(super) fn navigator(&mut self, ui: &mut egui::Ui, idx: &Index, tab: LeftTab) {
        let sections = self.sections();
        for root in pane_views::roots(tab) {
            self.quick_inputs.ui(ui, &self.session, &self.plugins, &mut self.shell.pane_views, &root);
        }
        match tab {
            LeftTab::Pages => {
                let stamp = self.page_stamp();
                self.page_marks.follow(stamp);
                let def = self.shell.pane_views.drawn(&self.plugins, &self.session.prj, ReportRoot::Page);
                self.pages_toolbar(ui, def.name == "pages_by_structure");
                self.fault_marks.follow(&self.session);
                self.page_filter.follow(&self.session, &self.shell.page_filter, ui.ctx());
                let env = PagesEnv {
                    area: self.session.prj.structures.work_area(&self.work_area).cloned(),
                    filter: self.page_filter.kept(),
                    scroll: self.scroll_nav,
                    limits: openecraft_panes::app::remote_ui::PageLimits {
                        shared: self.remote.shared.as_ref().filter(|_| self.current == crate::projects::MAIN),
                        sections,
                    },
                    faults: &self.fault_marks,
                    copy_targets: self.copy_targets(),
                    can_paste: self.page_clip.is_some(),
                    hide_switched_off: self.shell.hide_switched_off,
                    stamp,
                };
                let out = pages_pane(&mut self.session, &self.plugins, def, &mut self.page_marks, &mut self.switched_off_ui.rows, &env, ui);
                self.pages_asked(ui.ctx(), out);
            }
            LeftTab::Devices => {
                let (placing, selected) = (self.editor.place_tag.clone(), self.tree_tag());
                let can_create = self.cmd_enabled(Cmd::NewDevice);
                self.fault_marks.follow(&self.session);
                let out = self.devices_pane.ui(ui, &self.session, idx, &self.work_area, placing.as_deref(), selected.as_deref(), self.scroll_nav, &sections, &self.fault_marks, can_create);
                if let Some((tag, a)) = out.menu {
                    self.device_action(&ui.ctx().clone(), &tag, a);
                }
                if out.new_device {
                    self.run(&ui.ctx().clone(), Cmd::NewDevice);
                }
                if let Some(view) = out.view {
                    self.shell.pane_views.choose(&ReportRoot::Device, view);
                    ui.ctx().request_repaint();
                }
                if let Some((pg, id)) = out.jump {
                    self.goto(pg, id);
                }
            }
            LeftTab::Review => {
                let user = self.user_name();
                let out = super::review_ui::review_pane(&mut self.session, &mut self.editor, &mut self.review_ui, &user, ui);
                self.review_asked(ui.ctx(), out);
            }
            LeftTab::Connections => {
                let can = self.plugins.command("add_connection_definition").is_some();
                let out = self.connections_pane.ui(ui, &self.session, can);
                self.connections_asked(ui.ctx(), out);
            }
            LeftTab::Cables => {
                let (target, device) = (self.editor.cable_target.clone(), self.selected_tag());
                let can = openecraft_panes::app::cables_pane::CablesCan { add: self.plugins.command("add_cable").is_some(), rename: self.can_rename_cable(), cores: self.plugins.command("assign_core").is_some(), target: &target, device: device.as_deref(), sections: &sections };
                let out = self.cables_pane.ui(ui, &self.session, &can);
                self.cables_asked(ui.ctx(), out);
            }
            LeftTab::Layers => {
                let out = super::drawing_ui::layers_pane(&mut self.session, &self.plugins, &mut self.editor, ui);
                self.layers_asked(ui.ctx(), out);
            }
            LeftTab::Check => {
                let user = self.user_name();
                let out = super::check_ui::check_pane(&mut self.session, &self.plugins, &mut self.check_ui, &self.editor.selection, &user, ui);
                self.shell.message_filter = self.check_ui.kept();
                self.check_asked(ui.ctx(), out);
            }
            LeftTab::Unplaced => {
                let out = self.unplaced_pane.ui(ui, &self.session, &self.parts_db, &sections);
                self.places_action(&ui.ctx().clone(), out);
            }
            LeftTab::Plc => {
                let out = self.plc_pane.ui(ui, &self.session, &sections);
                self.places_action(&ui.ctx().clone(), out);
            }
            LeftTab::Strips => {
                let can_add = self.cmd_enabled(Cmd::NewTerminalStrip);
                let out = self.strips_pane.ui(ui, &self.session, can_add, &sections);
                self.places_action(&ui.ctx().clone(), out.places);
                if let Some((def, columns)) = out.columns {
                    match pane_views::set_columns(&mut self.session, &self.plugins, &def, columns) {
                        Ok(name) => self.shell.pane_views.choose(&def.root, &name),
                        Err(e) => self.notify_error(ui.ctx(), e),
                    }
                }
                if out.new_strip {
                    self.run(&ui.ctx().clone(), Cmd::NewTerminalStrip);
                }
                if let Some(tag) = out.spare {
                    self.add_spare_terminal(&ui.ctx().clone(), &tag);
                }
                if let Some(tag) = out.generate {
                    self.eng.generate = Some(openecraft_panes::app::terminal_gen_ui::GenerateUi::new(&tag));
                }
            }
        }
    }

    /// The commands above the page list, run by the window; `by_structure`: the pages are grouped by it.
    fn pages_toolbar(&mut self, ui: &mut egui::Ui, by_structure: bool) {
        openecraft_ui::ui_kit::toolbar(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                self.icon_cmd(ui, Cmd::NewSchematicPage);
                self.icon_cmd(ui, Cmd::NewSection);
                self.icon_cmd(ui, Cmd::PageProperties);
                if icons::toggle_button(ui, Icon::Tree, tr("Group the pages by structure"), by_structure).clicked() {
                    self.shell.pane_views.choose(&ReportRoot::Page, if by_structure { "pages" } else { "pages_by_structure" });
                    ui.ctx().request_repaint();
                }
                self.icon_cmd(ui, Cmd::MovePageUp);
                self.icon_cmd(ui, Cmd::MovePageDown);
                self.icon_cmd(ui, Cmd::RenumberPages);
                page_filter_ui::filter_choice(ui, &self.session.prj, &self.page_filter, &mut self.shell.page_filter);
            });
        });
    }

    /// Does what the Pages pane asked; the drop of a page or section, which may go to the window of another project.
    fn pages_asked(&mut self, ctx: &egui::Context, out: PagesOut) {
        let dropped = self.page_drop(&out.painter, &out.probe);
        match out.action.or(dropped) {
            PageAction::Goto(i) => self.goto_page(i, 0),
            PageAction::SwitchedOff(id) => self.open_switched_off_page(id),
            PageAction::Properties(i) => self.page_props = Some(i),
            PageAction::Lock(target, true) => {
                self.save_remote(vec![target]);
            }
            PageAction::Lock(target, false) => self.remote.lock(vec![target]),
            PageAction::Table => self.open_table(openecraft_core::tables::TableKind::Pages, ""),
            PageAction::Section(a) => self.section_action(ctx, a),
            PageAction::Rename(draft) => self.rename_pages = Some(*draft),
            PageAction::Structure(i, to) => self.ask_page_move(ctx, i, &to),
            PageAction::Run(i, cmd) => {
                self.goto_page(i, 0);
                self.run(ctx, cmd);
            }
            PageAction::CopyTo(i, to) => {
                if let Some(id) = self.session.prj.pages.get(i).map(|p| p.id) {
                    self.copy_pages_to(ctx, &[id], to);
                }
            }
            // The marks are the pane's own.
            PageAction::Mark(..) | PageAction::None => {}
        }
    }
}

impl App {
    /// The views a navigator pane can show, and the copy of the one shown into the project.
    pub(super) fn view_menu(&mut self, ui: &mut egui::Ui, tab: LeftTab) {
        let roots: Vec<ReportRoot> = pane_views::roots(tab).collect();
        if roots.is_empty() {
            return;
        }
        ui.menu_button(tr("Choose view"), |ui| {
            for root in &roots {
                if roots.len() > 1 {
                    ui.weak(match root {
                        ReportRoot::PlugContact => tr("Plugs"),
                        ReportRoot::PlugSide => root.title(),
                        _ => tr("Terminal strips"),
                    });
                }
                let shown = self.shell.pane_views.shown(&self.plugins, &self.session.prj, root.clone());
                for def in pane_views::offered(&self.plugins, &self.session.prj, root) {
                    if ui.radio(def.name == shown.name, pane_views::title(&def)).on_hover_text(&def.name).clicked() {
                        self.shell.pane_views.choose(root, &def.name);
                        ui.ctx().request_repaint();
                        ui.close();
                    }
                }
                let filters = self.plugins.command("set_view_filter").is_some();
                let filter = ui.add_enabled(filters, egui::Button::new(tr("Filter…"))).on_hover_text(tr("Lists only the objects whose properties fit; the filter is stored with a view of the project"));
                if filter.on_disabled_hover_text(tr("The plugin of this command is switched off")).clicked() {
                    self.view_filter = Some(openecraft_panes::app::view_filter_ui::ViewFilter::new(&self.session.prj, &shown));
                    ui.close();
                }
                let can = self.plugins.command("define_view").is_some() && self.plugins.view_of(&self.session.prj, &shown.name).is_some();
                let copy = ui.add_enabled(can, egui::Button::new(tr("Copy to project"))).on_hover_text(tr("Copies the view shown into the project, where the command define_view changes it, and shows the copy"));
                if copy.on_disabled_hover_text(tr("The plugin of this command is switched off")).clicked() {
                    match pane_views::copy_to_project(&mut self.session, &self.plugins, &shown) {
                        Ok(name) => self.shell.pane_views.choose(root, &name),
                        Err(e) => self.notify_error(ui.ctx(), e),
                    }
                    ui.ctx().request_repaint();
                    ui.close();
                }
                ui.separator();
            }
        });
    }
}

impl App {
    /// The window of the filter of a navigator.
    pub(super) fn view_filter_window(&mut self, ctx: &egui::Context) {
        let Some(mut st) = self.view_filter.take() else { return };
        let (window, esc) = self.dialogs.window(ctx, tr("Filter of the navigator"), "view_filter", None);
        let mut open = !esc;
        let mut ask = None;
        window.open(&mut open).resizable(true).default_width(520.0).show(ctx, |ui| ask = st.ui(ui, &self.session, &self.plugins, &mut self.shell.filter_schemes));
        match ask {
            Some(Ask::Save) => match st.save(&mut self.session, &self.plugins) {
                Ok(name) => {
                    self.shell.pane_views.choose(&st.def.root, &name);
                    self.shell.pane_views.forget_typed(&name);
                    open = false;
                }
                Err(e) => st.error = Some(e),
            },
            Some(Ask::Export { name, content }) => {
                let name = format!("{}.json", openecraft_core::manufacturing::file_stem(&name));
                match self.io.save_as(&name, (tr("Filter schemes (JSON)"), "json"), &content) {
                    Ok(Some(path)) => self.notify(ctx, tr_fmt!("Saved {}", path)),
                    Ok(None) => {}
                    Err(e) => st.error = Some(e),
                }
            }
            Some(Ask::Import) => self.io.open(ctx, crate::io::Purpose::FilterSchemes),
            None => {}
        }
        self.view_filter = open.then_some(st);
    }

    /// Takes the filter schemes of a file for the user.
    pub(super) fn import_filter_schemes(&mut self, ctx: &egui::Context, text: &str) {
        match self.shell.filter_schemes.import(text) {
            Ok(new) if new.is_empty() => self.notify(ctx, tr("The filter schemes of the file are there already")),
            Ok(new) => self.notify(ctx, tr_fmt!("Filter schemes imported: {}", new.join(", "))),
            Err(e) => self.notify_error(ctx, e),
        }
    }

    /// The table *Edit in table* of the pane menu opens for a navigator.
    pub(super) fn navigator_table(tab: LeftTab) -> Option<openecraft_core::tables::TableKind> {
        use openecraft_core::tables::TableKind;
        match tab {
            LeftTab::Pages => Some(TableKind::Pages),
            LeftTab::Devices => Some(TableKind::Devices),
            LeftTab::Connections => Some(TableKind::Connections),
            LeftTab::Cables => Some(TableKind::Cables),
            LeftTab::Plc => Some(TableKind::Plc),
            LeftTab::Strips => Some(TableKind::Terminals),
            _ => None,
        }
    }

    /// Opens Edit in table with a kind of rows (and a filter).
    pub(super) fn open_table(&mut self, kind: openecraft_core::tables::TableKind, filter: &str) {
        self.tables_ui.show(kind, filter);
        self.show_pane(Pane::Tool(ToolPane::Tables));
    }
}

impl App {
    pub(super) fn places_action(&mut self, ctx: &egui::Context, out: openecraft_panes::app::plc_pane::PlacesOut) {
        if let Some((page, id)) = out.jump {
            self.goto(page, id);
        }
        self.editor.place_in_sequence(out.place.into_iter().collect());
        if let Some(id) = out.delete {
            self.named_step(ctx, "delete_unplaced_function", serde_json::json!({ "id": id }));
        }
        self.editor.place_in_sequence(out.place_all);
    }
}
