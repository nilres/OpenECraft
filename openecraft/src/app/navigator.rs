use super::*;
pub(crate) use openecraft_panes::app::navigator::*;

/// The icon of a page in the page list: a schematic page drawn, the others as a character.
pub(super) fn page_icon(kind: PageKind) -> egui::Atom<'static> {
    if kind == PageKind::Schematic {
        egui::Atom::paint(egui::Vec2::splat(16.0), |ui, args| icons::paint(ui.painter(), args.rect, Icon::SchematicPage, args.fallback_text_color))
    } else {
        egui::Atom::from(openecraft_view::page_icon(kind))
    }
}

/// The view of the pages as the pane draws it.
pub(super) struct PageView {
    /// What each level of the view groups by.
    levels: Vec<openecraft_core::forms::LevelKey>,
    tree: openecraft_view::TreeNode,
    /// The index of the page of each row.
    pages: Vec<usize>,
}

impl PageView {
    /// The first page of a group, here or below.
    fn first(&self, g: &openecraft_view::TreeNode) -> Option<usize> {
        g.rows.iter().map(|&r| self.pages[r]).chain(g.children.iter().filter_map(|c| self.first(c))).min()
    }

    /// Whether the page `page` is in a group, here or below.
    fn holds(&self, g: &openecraft_view::TreeNode, page: usize) -> bool {
        g.rows.iter().any(|&r| self.pages[r] == page) || g.children.iter().any(|c| self.holds(c, page))
    }
}

impl App {
    #[allow(clippy::too_many_lines)]
    /// One navigator tab (a docked pane), with the work area chooser above it.
    pub(super) fn navigator(&mut self, ui: &mut egui::Ui, idx: &Index, tab: LeftTab) {
        let area = self.session.prj.structures.work_area(&self.work_area).cloned();
        match tab {
            LeftTab::Pages => {
                let stamp = self.page_stamp();
                self.page_marks.follow(stamp);
                self.page_rows_shown.borrow_mut().clear();
                openecraft_ui::ui_kit::toolbar(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        self.icon_cmd(ui, Cmd::NewSchematicPage);
                        self.icon_cmd(ui, Cmd::NewSection);
                        self.icon_cmd(ui, Cmd::PageProperties);
                        let tree = self.page_tree;
                        if icons::toggle_button(ui, Icon::Tree, tr("Group the pages by structure"), tree).clicked() {
                            self.page_tree = !tree;
                        }
                        self.icon_cmd(ui, Cmd::MovePageUp);
                        self.icon_cmd(ui, Cmd::MovePageDown);
                        self.icon_cmd(ui, Cmd::RenumberPages);
                    });
                });
                let view = self.page_view(area.as_ref());
                let prj = &self.session.prj;
                self.switched_off_ui.rows.follow(prj, prj.generation(), self.page_tree);
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    let mut action = PageAction::None;
                    // Rows are dragged to move pages and sections, not in the list by structure.
                    let mut probe = if self.page_tree { page_dnd::Probe::off() } else { page_dnd::Probe::new(ui, &self.session.prj) };
                    page_dnd::Probe::scroll_at_edges(ui);
                    match &view {
                        Ok(view) => action = self.page_node(ui, view, &view.tree, &mut probe),
                        Err(e) => {
                            ui.weak(e.as_str());
                        }
                    }
                    if self.page_tree {
                        // Pages are not dragged in the list by structure.
                    } else if !self.session.prj.sections.is_empty() {
                        // While dragging: the row for the top level, after the sections.
                        let strip = probe.dragged.is_some().then(|| {
                            ui.add_space(4.0);
                            let r = ui.add(egui::Label::new(RichText::new(tr("(top level)")).weak()).selectable(false));
                            r.rect.expand2(egui::vec2(0.0, 2.0)).with_max_x(ui.clip_rect().right() - 2.0)
                        });
                        probe.below(strip);
                    } else {
                        probe.below(None);
                    }
                    if let Some(a) = self.page_drop(ui, &probe) {
                        action = action.or(PageAction::Section(a));
                    }
                    let (goto, lock_action) = match action {
                        PageAction::Goto(i) => {
                            self.page_marks = Default::default();
                            (Some(i), None)
                        }
                        PageAction::SwitchedOff(id) => {
                            self.open_switched_off_page(id);
                            (None, None)
                        }
                        PageAction::Mark(i, shift) => {
                            let rows = self.page_rows_shown.borrow().clone();
                            self.page_marks.click(i, self.session.page, stamp, &rows, !shift, shift);
                            (None, None)
                        }
                        PageAction::Properties(i) => {
                            self.page_props = Some(i);
                            (None, None)
                        }
                        PageAction::Lock(t, r) => (None, Some((t, r))),
                        PageAction::Table => {
                            self.open_table(openecraft_core::tables::TableKind::Pages, "");
                            (None, None)
                        }
                        PageAction::Section(a) => {
                            self.section_action(ui.ctx(), a);
                            (None, None)
                        }
                        PageAction::Run(i, cmd) => {
                            // A page right-clicked outside the marked ones is the page the command acts on.
                            if !self.page_marks.is_marked(i) {
                                self.page_marks = Default::default();
                            }
                            self.goto_page(i, 0);
                            self.run(&ui.ctx().clone(), cmd);
                            (None, None)
                        }
                        PageAction::CopyTo(i, to) => {
                            if let Some(id) = self.session.prj.pages.get(i).map(|p| p.id) {
                                self.copy_pages_to(&ui.ctx().clone(), &[id], to);
                            }
                            (None, None)
                        }
                        PageAction::None => (None, None),
                    };
                    if let Some(i) = goto {
                        self.goto_page(i, 0);
                    }
                    if let Some((target, release)) = lock_action {
                        if release {
                            self.save_remote(vec![target]);
                        } else {
                            self.remote.lock(vec![target]);
                        }
                    }
                });
            }
            LeftTab::Devices => {
                let (placing, selected) = (self.editor.place_tag.clone(), self.tree_tag());
                let out = self.devices_pane.ui(ui, &self.session, idx, &self.work_area, placing.as_deref(), selected.as_deref(), self.scroll_nav);
                if let Some((tag, a)) = out.menu {
                    self.device_action(&tag, a);
                }
                if let Some((pg, id)) = out.jump {
                    self.goto(pg, id);
                }
            }
            LeftTab::Review => {
                egui::ScrollArea::vertical().id_salt("review_tab").auto_shrink([false, false]).show(ui, |ui| self.review_tab(ui));
            }
            LeftTab::Connections => self.connections_tab(ui),
            LeftTab::Cables => self.cables_tab(ui, idx),
            LeftTab::Layers => self.layers_tab(ui),
            LeftTab::Check => self.check_tab(ui),
            LeftTab::Unplaced => self.unplaced_tab(ui),
            LeftTab::Plc => self.plc_tab(ui),
            LeftTab::Strips => self.strips_tab(ui),
        }
    }
}

impl App {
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
    /// The view of the pages the pane shows: by the page tree or by section ([`App::page_tree`]),
    /// the page open shown whatever the work area.
    fn page_view(&mut self, area: Option<&structure::WorkArea>) -> Result<PageView, String> {
        let prj = &self.session.prj;
        let name = if self.page_tree { "pages_by_structure" } else { "pages" };
        let def = self.plugins.view_of(prj, name).ok_or_else(|| tr_fmt!("Unknown view: {}", name).to_string())?;
        let at: std::collections::HashMap<u64, usize> = prj.pages.iter().enumerate().map(|(i, p)| (p.id, i)).collect();
        let current = prj.pages.get(self.session.page).map(|p| openecraft_core::properties::Object::Page(p.id));
        let params = openecraft_view::ViewParams { area, current, ..Default::default() };
        let (tree, rows) = self.session.view(&self.plugins, name, &params)?;
        let pages = rows.rows.iter().map(|r| if let openecraft_core::properties::Object::Page(id) = r.object { at[&id] } else { usize::MAX }).collect();
        Ok(PageView { levels: def.levels.into_iter().map(|l| l.by).collect(), tree, pages })
    }

    /// The pages and groups of a node of the view of the pages, the groups that stand among the
    /// pages (the panel layout) at their place.
    pub(super) fn page_node(&self, ui: &mut egui::Ui, view: &PageView, node: &openecraft_view::TreeNode, probe: &mut page_dnd::Probe) -> PageAction {
        let mut action = PageAction::None;
        let mut children = node.children.iter().peekable();
        for (n, &row) in node.rows.iter().enumerate() {
            while let Some(c) = children.next_if(|c| c.among == Some(n)) {
                action = action.or(self.page_group(ui, view, c, probe));
            }
            let page = view.pages[row];
            action = action.or(self.switched_off_rows(ui, self.switched_off_ui.rows.before(page)));
            action = action.or(self.page_row(ui, page, probe));
            action = action.or(self.switched_off_rows(ui, self.switched_off_ui.rows.after(page)));
        }
        for c in children {
            action = action.or(self.page_group(ui, view, c, probe));
        }
        action
    }

    /// A group of the view of the pages: a group of the page tree, a section, the panel layout or
    /// the pages of an enclosure.
    fn page_group(&self, ui: &mut egui::Ui, view: &PageView, g: &openecraft_view::TreeNode, probe: &mut page_dnd::Probe) -> PageAction {
        use openecraft_core::forms::LevelKey;
        let prj = &self.session.prj;
        match g.level().and_then(|l| view.levels.get(l)) {
            Some(LevelKey::Section) => self.section_node(ui, view, g, probe),
            Some(LevelKey::PanelLayout) => {
                let here = |g: &openecraft_view::TreeNode| self.scroll_nav && view.holds(g, self.session.page);
                let first = view.first(g).and_then(|i| prj.pages.get(i)).map_or(0, |p| p.id);
                let group = openecraft_ui::tree::node(ui, egui::CollapsingHeader::new(&g.title).default_open(true).open(here(g).then_some(true)), ("panel_pages", first), |ui| {
                    let mut action = PageAction::None;
                    for panel in &g.children {
                        let enclosure: u64 = panel.id().parse().unwrap_or_default();
                        let header = openecraft_ui::tree::node(ui, egui::CollapsingHeader::new(&panel.title).default_open(true).open(here(panel).then_some(true)), ("panel_pages", first, enclosure), |ui| self.page_node(ui, view, panel, probe));
                        probe.over(header.header_response.rect);
                        action = action.or(header.body_returned.unwrap_or(PageAction::None));
                    }
                    action
                });
                probe.over(group.header_response.rect);
                group.body_returned.unwrap_or(PageAction::None)
            }
            _ => {
                let mut action = PageAction::None;
                openecraft_ui::tree::node(ui, egui::CollapsingHeader::new(&g.title).default_open(true), ("ptree", g.id()), |ui| {
                    action = self.page_node(ui, view, g, probe);
                });
                action
            }
        }
    }

    /// One page of the page list; it is dragged to move it between pages or onto a
    /// section.
    pub(super) fn page_row(&self, ui: &mut egui::Ui, i: usize, probe: &mut page_dnd::Probe) -> PageAction {
        let pg = &self.session.prj.pages[i];
        let mut text = egui::text::LayoutJob::default();
        let dragged = probe.dragged == Some(page_dnd::Dragged::Page(i));
        let color = if dragged { ui.visuals().weak_text_color() } else { ui.visuals().text_color() };
        let style = egui::TextFormat { color, ..Default::default() };
        let name = if self.page_tree { pg.name.clone() } else { structure::page_full_name(pg) };
        text.append(&format!("{name}   {}", pg.description), 0.0, style.clone());
        if let Some((mark, color)) = self.page_lock_mark(pg.id) {
            text.append(&mark, 8.0, egui::TextFormat { color, ..style });
        }
        let sectioned = !self.session.prj.sections.is_empty();
        self.page_rows_shown.borrow_mut().push(i);
        let marked = i == self.session.page || self.page_marks.is_marked(i);
        let mut r = ui.add(egui::Button::selectable(marked, (page_icon(pg.kind), text)));
        if probe.enabled {
            r = r.interact(egui::Sense::drag());
            r.dnd_set_drag_payload(page_dnd::Dragged::Page(i));
            probe.page(&self.session.prj, r.rect, i);
        }
        if i == self.session.page && self.scroll_nav {
            r.scroll_to_me(None);
        }
        let mut action = PageAction::None;
        if r.clicked() {
            let m = ui.input(|input| input.modifiers);
            action = if m.shift || m.command { PageAction::Mark(i, m.shift) } else { PageAction::Goto(i) };
        }
        r.context_menu(|ui| {
            if ui.button(tr("Page properties…")).clicked() {
                action = PageAction::Properties(i);
                ui.close();
            }
            if ui.button(tr("Open in a new page tab")).clicked() {
                action = PageAction::Goto(i);
                ui.close();
            }
            if ui.button(tr("Edit in table…")).clicked() {
                action = PageAction::Table;
                ui.close();
            }
            ui.separator();
            use crate::commands::{def, Cmd};
            let copies = openecraft_core::transfer::copies(pg.kind);
            let commands = [
                (Cmd::NewSchematicPage, true),
                (Cmd::RenumberPages, true),
                (Cmd::DuplicatePage, copies),
                (Cmd::CopyPages, copies),
                (Cmd::PastePages, self.page_clip.is_some()),
                (Cmd::DeletePage, self.session.prj.pages.len() > 1 && !pg.locked),
            ];
            for (cmd, enabled) in commands {
                if ui.add_enabled(enabled, egui::Button::new(tr(def(cmd).title))).clicked() {
                    action = PageAction::Run(i, cmd);
                    ui.close();
                }
            }
            // Pages of the panel layout and of buildings stay in their project.
            let targets = if openecraft_core::transfer::copies(pg.kind) { self.copy_targets() } else { Vec::new() };
            if !targets.is_empty() {
                ui.menu_button(tr("Copy to project"), |ui| {
                    for (n, label) in targets {
                        if ui.button(label).clicked() {
                            action = PageAction::CopyTo(i, n);
                            ui.close();
                        }
                    }
                });
            }
            if sectioned {
                ui.menu_button(tr("Move to section"), |ui| {
                    let current = openecraft_core::sections::of_page(&self.session.prj, i);
                    for (id, title) in self.section_choices() {
                        if ui.add_enabled(id != current, egui::Button::new(title)).clicked() {
                            action = PageAction::Section(sections_ui::SectionAction::MovePage(i, id));
                            ui.close();
                        }
                    }
                });
            }
            if self.front_shared().is_some() {
                ui.separator();
                if let Some((t, release)) = self.page_lock_menu(ui, pg.id) {
                    action = PageAction::Lock(t, release);
                }
            }
        });
        if r.double_clicked() {
            action = PageAction::Properties(i);
        }
        action
    }
}

impl App {
    /// Unplaced PLC channels and part functions, grouped by device; a click places one.
    fn unplaced_tab(&mut self, ui: &mut egui::Ui) {
        let prj = &self.session.prj;
        let channels = openecraft_core::unplaced::plc_channels(prj);
        let functions = openecraft_core::unplaced::device_functions(prj, Some(&self.parts_db));
        let potentials = openecraft_core::unplaced::potentials(prj);
        let mut start = None;
        ui.weak(tr("Drag an entry into the page, or click it and then click into the page."));
        egui::ScrollArea::vertical().id_salt("unplaced").auto_shrink([false, false]).show(ui, |ui| {
            for (title, list) in [(tr("PLC channels"), &channels), (tr("Functions of the parts"), &functions), (tr("Defined potentials"), &potentials)] {
                openecraft_ui::tree::node(ui, egui::CollapsingHeader::new(RichText::new(tr_fmt!("{} ({})", title, list.len())).strong()).default_open(true), title, |ui| {
                    let mut tags: Vec<&String> = list.iter().map(|u| &u.tag).collect();
                    tags.dedup();
                    for tag in tags {
                        let items: Vec<&openecraft_core::unplaced::Unplaced> = list.iter().filter(|u| &u.tag == tag).collect();
                        openecraft_ui::tree::node(ui, egui::CollapsingHeader::new(RichText::new(format!("{tag}  ({})", items.len())).monospace()), (title, tag), |ui| {
                            for u in items {
                                let payload = crate::editor::PlacePayload { symbol: u.symbol, tag: u.tag.clone(), label: u.label.clone(), pins: u.pins.clone() };
                                let r = super::drag_source(ui, ui.make_persistent_id(("unplaced", &u.tag, &u.title)), payload, |ui| ui.link(&u.title).on_hover_text(tr("Click, or drag it into the page")));
                                if r.clicked() {
                                    start = Some(u.clone());
                                }
                            }
                        });
                    }
                    if list.is_empty() {
                        ui.weak(tr("(no entries)"));
                    }
                });
            }
        });
        if let Some(u) = start {
            self.editor.set_tool(Tool::Place(u.symbol));
            self.editor.place_tag = Some(u.tag.clone());
            self.editor.place_once = Some((u.label, u.pins));
        }
    }

    /// The PLC pane: a click shows a placed channel or starts placing a free one.
    fn plc_tab(&mut self, ui: &mut egui::Ui) {
        let out = self.plc_pane.ui(ui, &self.session);
        self.places_action(out);
    }

    /// The Strips / plugs pane: a click shows a placed terminal or pin or starts placing another one.
    fn strips_tab(&mut self, ui: &mut egui::Ui) {
        let can_add = self.cmd_enabled(Cmd::NewTerminalStrip);
        let out = self.strips_pane.ui(ui, &self.session, can_add);
        self.places_action(out.places);
        if out.new_strip {
            self.run(&ui.ctx().clone(), Cmd::NewTerminalStrip);
        }
        if let Some(tag) = out.spare {
            self.add_spare_terminal(&ui.ctx().clone(), &tag);
        }
    }

    fn places_action(&mut self, out: openecraft_panes::app::plc_pane::PlacesOut) {
        if let Some((page, id)) = out.jump {
            self.goto(page, id);
        }
        if let Some(p) = out.place {
            self.editor.set_tool(Tool::Place(p.symbol));
            self.editor.place_tag = Some(p.tag);
            self.editor.place_once = Some((p.label, p.pins));
        }
    }
}
