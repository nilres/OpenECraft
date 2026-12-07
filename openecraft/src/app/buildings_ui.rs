use super::App;
use egui::RichText;
use openecraft_core::panel::solar::strings;
use openecraft_core::panel::{self, buildings as bld, earthing, roofs, solar};
use openecraft_i18n::{tr, tr_fmt};
use openecraft_ui::icons::{self, Icon};
pub(crate) use openecraft_panes::app::buildings_ui::*;

impl App {
    #[allow(clippy::too_many_lines)]
    pub(super) fn buildings_pane(&mut self, ui: &mut egui::Ui) {
        let folder = self.ref_folder();
        let (prj, st, an) = (self.session.prj.legacy_mut(), &mut self.buildings_ui, &self.session.analysis);
        let mut ref_action = None;
        ui.horizontal_wrapped(|ui| {
            if icons::text_button(ui, Icon::Plus, tr("New building")).on_hover_text(tr("A building with one level at ground level, beside what stands in the plant")).clicked() {
                let name = bld::free_building_name(&prj.layout);
                match bld::add_building(prj, &name) {
                    Ok(bi) => {
                        st.sel = bi;
                        st.status.clear();
                    }
                    Err(e) => st.status = e,
                }
            }
            ui.weak(tr("Rooms stand on the levels of a building; shafts join rooms on different levels, links join the building entries of different buildings."));
        });
        if !st.status.is_empty() {
            ui.colored_label(crate::style::warning(), st.status.as_str());
        }
        let problems = bld::problems(prj);
        if !problems.is_empty() {
            egui::CollapsingHeader::new(RichText::new(tr_fmt!("{} problems", problems.len())).color(crate::style::warning())).id_salt("bldproblems").show(ui, |ui| {
                for p in &problems {
                    ui.label(p.message());
                }
            });
        }
        ui.horizontal_wrapped(|ui| {
            for tab in Tab::ALL {
                ui.selectable_value(&mut st.tab, tab, tab.title()).on_hover_text(tab.tip());
            }
        });
        ui.separator();
        let mut open_plan = None;
        let mut site_tool = None;
        egui::ScrollArea::vertical().id_salt(("bldscroll", st.tab as u8)).auto_shrink([false, false]).show(ui, |ui| {
            if st.tab == Tab::Site {
                site_tool = plot_section(ui, prj).or(ground_section(ui, prj));
                ui.separator();
                if !prj.layout.buildings.is_empty() {
                    links_section(ui, prj, st);
                    ui.separator();
                }
            }
            if prj.layout.buildings.is_empty() {
                ui.weak(tr("No building yet: create one with New building, then put rooms on its levels."));
                return;
            }
            st.sel = st.sel.min(prj.layout.buildings.len() - 1);
            if st.tab != Tab::Site {
                ui.horizontal_wrapped(|ui| {
                    for (bi, b) in prj.layout.buildings.iter().enumerate() {
                        if ui.selectable_label(st.sel == bi, b.name.as_str()).clicked() {
                            st.sel = bi;
                            st.level = 0;
                        }
                    }
                });
                ui.separator();
            }
            let bi = st.sel;
            match st.tab {
                Tab::Site | Tab::FloorPlan | Tab::Installation => {}
                Tab::Building => {
                    building_section(ui, prj, st, bi);
                    if st.sel >= prj.layout.buildings.len() {
                        return;
                    }
                    ui.separator();
                    levels_section(ui, prj, st, bi);
                    ui.separator();
                    shafts_section(ui, prj, bi);
                    ui.separator();
                    stairs_section(ui, prj, st, bi);
                }
                Tab::Roofs => roofs_section(ui, prj, st, bi),
                Tab::Earthing => earthing_section(ui, prj, bi),
            }
            ui.separator();
            open_plan = site_plan_section(ui, prj, st, an, folder.as_deref(), &mut ref_action);
        });
        if let Some(a) = ref_action {
            self.ref_drawing_action(ui.ctx(), a);
        }
        if let Some(tool) = site_tool {
            self.panel_ui.choose_site_tool(tool);
        }
        if let Some(level) = open_plan {
            self.io.open(ui.ctx(), crate::io::Purpose::FloorPlan(level));
        }
    }
}

impl App {
    /// The properties of the PV array selected in the 3D view or the site plan in a
    /// window: everything about it, and below that the same settings as in the
    /// Buildings pane.
    pub(super) fn pv_properties(&mut self, ctx: &egui::Context) {
        let Some(id) = self.panel_ui.selected_array else { return };
        let Some(at) = solar::find(&self.session.prj.layout, id) else {
            self.panel_ui.selected_array = None;
            return;
        };
        let view = PvView::of(&self.session.prj);
        let mut open = true;
        let mut add_string = false;
        let mut add_listed = false;
        let mut delete = false;
        let name = solar::array(&self.session.prj.layout, at).map(|a| a.name.clone()).unwrap_or_default();
        let title = if at.roof.is_some() { tr_fmt!("PV array {}", name) } else { tr_fmt!("Freestanding PV array {}", name) };
        egui::Window::new(title).id(egui::Id::unique("pv_properties")).open(&mut open).default_width(560.0).resizable(true).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.panel_ui.hide_pv_modules, tr("Hide PV modules")).on_hover_text(tr("Leave out the modules of the PV arrays in the 3D view: their rails, roof hooks, mounting bases, earthing and cabling are seen"));
                ui.checkbox(&mut self.panel_ui.see_through_pv, tr("See-through PV modules")).on_hover_text(tr("Show the modules of the PV arrays see-through in the 3D view: the wiring of the modules to each other under them is seen"));
            });
            ui.separator();
            egui::ScrollArea::vertical().max_height(560.0).auto_shrink([false, true]).show(ui, |ui| {
                add_listed = pv_summary(ui, &self.session.prj, at);
                ui.add_space(6.0);
                egui::CollapsingHeader::new(RichText::new(tr("Change")).strong()).id_salt(("pvpropsedit", id)).show(ui, |ui| {
                    if let Some(a) = solar::array_mut(&mut self.session.prj.legacy_mut().layout, at) {
                        ui.push_id("pvpropsarray", |ui| (delete, add_string) = pv_array(ui, a, at.roof.is_none(), &view));
                    }
                });
            });
        });
        let prj = self.session.prj.legacy_mut();
        if add_string || add_listed {
            if let Err(e) = strings::add_string(prj, at) {
                self.panel_ui.status = e;
            }
        }
        if delete {
            if let Some(list) = solar::arrays_at_mut(&mut prj.layout, at.roof) {
                list.remove(at.index);
            }
            self.panel_ui.selected_array = None;
        }
        if !open {
            self.panel_ui.selected_array = None;
        }
    }

    /// The roof picked in the 3D view in the layout properties: its settings, its roof
    /// windows and PV arrays; a new roof window or PV array goes where it was clicked
    /// and the new array is selected. False when no roof is picked.
    pub(super) fn roof_properties(&mut self, ui: &mut egui::Ui) -> bool {
        let Some(t) = self.panel_ui.selected_roof else { return false };
        let prj = self.session.prj.legacy_mut();
        let Some(k) = prj.layout.buildings.get(t.building).and_then(|b| b.roofs.iter().position(|r| r.id == t.roof)) else {
            self.panel_ui.selected_roof = None;
            return false;
        };
        let bi = t.building;
        let view = PvView::of(prj);
        ui.heading(tr("Properties"));
        let b = &mut prj.layout.buildings[bi];
        ui.label(RichText::new(tr_fmt!("Roof {} of building {}", b.roofs[k].name, b.name)).strong());
        ui.weak(tr_fmt!("Clicked at x {} mm, z {} mm in the floor plan of the building: a new roof window or PV array goes there.", format!("{:.0}", t.at[0]), format!("{:.0}", t.at[1])));
        ui.add_space(4.0);
        let r = &mut b.roofs[k];
        let asks = ui.push_id("roofprops", |ui| roof_editor(ui, r, k, &view, true)).inner;
        *r = roofs::checked_roof(r.clone());
        if let Some(id) = apply_roof_asks(prj, bi, k, &asks, Some(t.at)) {
            self.panel_ui.selected_array = Some(id);
        }
        if asks.remove {
            self.panel_ui.selected_roof = None;
        }
        true
    }
}

impl App {
    /// The properties of the earth electrode, the lightning protection or the
    /// air-termination rod selected in the 3D view or the site plan, in a window: what it
    /// is and its material, and all its settings.
    #[allow(clippy::too_many_lines)]
    pub(super) fn earthing_properties(&mut self, ctx: &egui::Context) {
        use panel::lightning::{self as lps, Owner};
        let Some((bi, owner)) = self.panel_ui.selected_earthing else { return };
        let prj = self.session.prj.legacy_mut();
        let Some(b) = prj.layout.buildings.get(bi) else {
            self.panel_ui.selected_earthing = None;
            return;
        };
        let exists = match owner {
            Owner::Electrode(id) => b.electrodes.iter().any(|e| e.id == id),
            Owner::Lightning => b.lightning.is_some(),
            Owner::AirRod(id) => b.lightning.as_ref().is_some_and(|lp| lp.rods.iter().any(|r| r.id == id)),
        };
        if !exists {
            self.panel_ui.selected_earthing = None;
            return;
        }
        let poses = panel::site_poses(prj);
        let busbars = solar::cabling::earthing_busbars(prj);
        let title = match owner {
            Owner::Electrode(id) => b.electrodes.iter().find(|e| e.id == id).map_or_else(String::new, |e| format!("{} {}  ·  {}", tr(e.kind.title()), e.name, b.name)),
            Owner::Lightning => tr_fmt!("Lightning protection of building {}", b.name),
            Owner::AirRod(id) => b.lightning.as_ref().and_then(|lp| lp.rods.iter().find(|r| r.id == id)).map_or_else(String::new, |r| format!("{} {}  ·  {}", tr("Air-termination rod"), r.name, b.name)),
        };
        // What the window shows besides the settings, worked out before they change.
        let material: Vec<(String, f32)> = match owner {
            Owner::Electrode(id) => {
                let mut one = prj.clone();
                one.layout.buildings[bi].electrodes.retain(|e| e.id == id);
                one.layout.buildings[bi].lightning = None;
                earthing::material(&one, &poses, bi)
            }
            _ => lps::material(prj, &poses, bi),
        };
        let material: Vec<(String, f32, String)> = material
            .into_iter()
            .map(|(n, q)| {
                let d = prj.parts.iter().chain(openecraft_core::parts::catalog()).find(|p| p.number == n).map_or_else(String::new, |p| p.description.clone());
                (n, q, d)
            })
            .collect();
        let electrode_parts = |kind: panel::ElectrodeKind| parts_of(prj, kind.subgroup(), None);
        let (rod_parts, wire_parts) = (electrode_parts(panel::ElectrodeKind::Rod), electrode_parts(panel::ElectrodeKind::Ring));
        let (conductor_parts, roof_holders, wall_holders, air_rods) = (
            parts_of(prj, "Lightning protection conductor", None),
            parts_of(prj, "Conductor holder", Some("roof")),
            parts_of(prj, "Conductor holder", Some("wall")),
            parts_of(prj, "Air-termination rod", None),
        );
        let geometry = lps::geometry(prj, &poses, bi);
        let unprotected = lps::unprotected_arrays(prj, &poses, bi);
        let lengths: Vec<(u64, f32)> = b.electrodes.iter().map(|e| (e.id, earthing::length(&earthing::paths(prj, &poses, bi, e)))).collect();
        let auto_parts: Vec<(u64, String)> = b.electrodes.iter().map(|e| (e.id, earthing::part_of(prj, &panel::Electrode { part: String::new(), ..e.clone() }))).collect();
        let auto_conductor = b.lightning.as_ref().map(|lp| lps::conductor(prj, &panel::Lightning { part: String::new(), ..lp.clone() })).unwrap_or_default();
        let auto_rods: Vec<(u64, String)> = b.lightning.as_ref().map(|lp| lp.rods.iter().map(|r| (r.id, lps::rod_part(prj, &panel::AirRod { part: String::new(), ..r.clone() }))).collect()).unwrap_or_default();
        let mut open = true;
        let mut remove = false;
        let b = &mut prj.layout.buildings[bi];
        egui::Window::new(title).id(egui::Id::unique("earthing_properties")).open(&mut open).default_width(520.0).resizable(true).show(ctx, |ui| {
            egui::ScrollArea::vertical().max_height(560.0).auto_shrink([false, true]).show(ui, |ui| {
                let row = |ui: &mut egui::Ui, name: String| {
                    ui.label(RichText::new(name).weak());
                };
                match owner {
                    Owner::Electrode(id) => {
                        let Some(e) = b.electrodes.iter_mut().find(|e| e.id == id) else { return };
                        egui::Grid::new(("earthprops", id)).num_columns(2).striped(true).spacing([12.0, 5.0]).show(ui, |ui| {
                            row(ui, tr("Name").into());
                            ui.text_edit_singleline(&mut e.name);
                            ui.end_row();
                            row(ui, tr("Material").into());
                            let current = earthing::material_of(e);
                            material_combo(ui, ("earthmat", id), &mut e.material, current);
                            ui.end_row();
                            row(ui, tr("Diameter").into());
                            let rod = e.kind == panel::ElectrodeKind::Rod;
                            ui.add(egui::DragValue::new(&mut e.diameter).speed(0.5).range(if rod { 10.0..=40.0 } else { 0.0..=20.0 }).clamp_existing_to_range(false).suffix(" mm")).on_hover_text(if rod { tr("Diameter of the rod") } else { tr("Diameter of a round wire; 0: a flat strip 30 x 3.5 mm") });
                            ui.end_row();
                            match e.kind {
                                panel::ElectrodeKind::Rod => {
                                    row(ui, tr("Length of the rod").into());
                                    ui.add(egui::DragValue::new(&mut e.length).speed(10.0).range(500.0..=30_000.0).clamp_existing_to_range(false).suffix(" mm"));
                                    ui.end_row();
                                    row(ui, tr("Depth of its top below the ground").into());
                                    ui.add(egui::DragValue::new(&mut e.depth).speed(10.0).range(0.0..=5000.0).clamp_existing_to_range(false).suffix(" mm"));
                                    ui.end_row();
                                    row(ui, tr("Place").into());
                                    ui.horizontal(|ui| {
                                        ui.add(egui::DragValue::new(&mut e.x).speed(10.0).prefix("x ").suffix(" mm"));
                                        ui.add(egui::DragValue::new(&mut e.z).speed(10.0).prefix("z ").suffix(" mm"));
                                    });
                                    ui.end_row();
                                }
                                panel::ElectrodeKind::Ring => {
                                    row(ui, tr("How far outside the outer walls").into());
                                    ui.add(egui::DragValue::new(&mut e.distance).speed(10.0).range(0.0..=10_000.0).clamp_existing_to_range(false).suffix(" mm"));
                                    ui.end_row();
                                    row(ui, tr("Depth below the ground").into());
                                    ui.add(egui::DragValue::new(&mut e.depth).speed(10.0).range(0.0..=5000.0).clamp_existing_to_range(false).suffix(" mm"));
                                    ui.end_row();
                                }
                                panel::ElectrodeKind::Foundation => {
                                    row(ui, tr("How far inside the outer walls").into());
                                    ui.add(egui::DragValue::new(&mut e.distance).speed(10.0).range(0.0..=10_000.0).clamp_existing_to_range(false).suffix(" mm"));
                                    ui.end_row();
                                    row(ui, tr("Largest mesh").into());
                                    ui.add(egui::DragValue::new(&mut e.mesh).speed(100.0).range(2000.0..=50_000.0).clamp_existing_to_range(false).suffix(" mm"));
                                    ui.end_row();
                                }
                            }
                            row(ui, tr("Part").into());
                            let auto = auto_parts.iter().find(|a| a.0 == id).map_or("", |a| a.1.as_str());
                            part_combo(ui, ("earthpart", id), &mut e.part, auto, if rod { &rod_parts } else { &wire_parts });
                            ui.end_row();
                            row(ui, tr("Main earthing busbar").into());
                            let shown = if e.busbar.is_empty() { tr("No busbar").to_string() } else { e.busbar.clone() };
                            egui::ComboBox::from_id_salt(("earthbus", id)).selected_text(shown).width(230.0).show_ui(ui, |ui| {
                                ui.selectable_value(&mut e.busbar, String::new(), tr("No busbar"));
                                for t in &busbars {
                                    ui.selectable_value(&mut e.busbar, t.clone(), t.as_str());
                                }
                            });
                            ui.end_row();
                            if !rod {
                                row(ui, tr("Length").into());
                                ui.label(format!("{:.1} m", lengths.iter().find(|l| l.0 == id).map_or(0.0, |l| l.1) / 1000.0));
                                ui.end_row();
                            }
                        });
                        *e = earthing::checked(e.clone());
                        ui.add_space(6.0);
                        material_rows(ui, ("earthmatrows", id), &material);
                        ui.add_space(4.0);
                        if icons::text_button(ui, Icon::Delete, tr("Delete earth electrode")).clicked() {
                            remove = true;
                        }
                    }
                    Owner::Lightning => {
                        let Some(lp) = b.lightning.as_mut() else { return };
                        egui::Grid::new(("lpsprops", bi)).num_columns(2).striped(true).spacing([12.0, 5.0]).show(ui, |ui| {
                            row(ui, tr("Class").into());
                            egui::ComboBox::from_id_salt(("lpsclass", bi)).selected_text(tr_fmt!("Class {}", lps::class_name(lp.class))).show_ui(ui, |ui| {
                                for c in 1..=4u8 {
                                    ui.selectable_value(&mut lp.class, c, tr_fmt!("Class {}", lps::class_name(c)));
                                }
                            });
                            ui.end_row();
                            row(ui, tr("Down conductors").into());
                            ui.add(egui::DragValue::new(&mut lp.down_conductors).range(0..=200).clamp_existing_to_range(false)).on_hover_text(tr("Number of down conductors (0: as many as the class needs for the walls)"));
                            ui.end_row();
                            row(ui, tr("Material").into());
                            let current = lps::material_of(lp);
                            material_combo(ui, ("lpsmat", bi), &mut lp.material, current);
                            ui.end_row();
                            row(ui, tr("Diameter").into());
                            ui.add(egui::DragValue::new(&mut lp.diameter).speed(0.5).range(5.0..=20.0).clamp_existing_to_range(false).suffix(" mm"));
                            ui.end_row();
                            row(ui, tr("Conductor").into());
                            part_combo(ui, ("lpspart", bi), &mut lp.part, &auto_conductor, &conductor_parts);
                            ui.end_row();
                            row(ui, tr("Holders on the roof").into());
                            part_combo(ui, ("lpsroofh", bi), &mut lp.roof_holder, "GEN.LP-HOLDER-ROOF", &roof_holders);
                            ui.end_row();
                            row(ui, tr("Holders on the walls").into());
                            part_combo(ui, ("lpswallh", bi), &mut lp.wall_holder, "GEN.LP-HOLDER-WALL", &wall_holders);
                            ui.end_row();
                            row(ui, tr("Holder distance").into());
                            ui.add(egui::DragValue::new(&mut lp.holder_spacing).speed(10.0).range(300.0..=3000.0).clamp_existing_to_range(false).suffix(" mm")).on_hover_text(tr("Greatest distance of the conductor holders on the roof and on the walls"));
                            ui.end_row();
                            row(ui, tr("Test joints").into());
                            ui.add(egui::DragValue::new(&mut lp.test_joint).speed(10.0).range(300.0..=2000.0).clamp_existing_to_range(false).suffix(" mm")).on_hover_text(tr("Height of the test joints above the ground"));
                            ui.end_row();
                            if let Some(g) = &geometry {
                                row(ui, tr("Down conductors").into());
                                ui.label(tr_fmt!("{} down conductors with test joints, {} m of conductors", g.count(lps::LpsKind::Down), format!("{:.1}", (g.length(lps::LpsKind::AirTermination) + g.length(lps::LpsKind::Roof) + g.length(lps::LpsKind::Down)) / 1000.0)));
                                ui.end_row();
                            }
                        });
                        *lp = lps::checked(lp.clone());
                        for a in &unprotected {
                            ui.colored_label(crate::style::warning(), tr_fmt!("PV array {} lies outside the protection of the air-termination system", a));
                        }
                        ui.add_space(6.0);
                        material_rows(ui, ("lpsmatrows", bi), &material);
                        ui.add_space(4.0);
                        if icons::text_button(ui, Icon::Delete, tr("Remove the lightning protection system")).clicked() {
                            remove = true;
                        }
                    }
                    Owner::AirRod(id) => {
                        let Some(lp) = b.lightning.as_mut() else { return };
                        let Some(r) = lp.rods.iter_mut().find(|r| r.id == id) else { return };
                        egui::Grid::new(("rodprops", id)).num_columns(2).striped(true).spacing([12.0, 5.0]).show(ui, |ui| {
                            row(ui, tr("Name").into());
                            ui.text_edit_singleline(&mut r.name);
                            ui.end_row();
                            row(ui, tr("Place").into());
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(&mut r.x).speed(10.0).prefix("x ").suffix(" mm"));
                                ui.add(egui::DragValue::new(&mut r.z).speed(10.0).prefix("z ").suffix(" mm"));
                            });
                            ui.end_row();
                            row(ui, tr("Height of the rod above the covering").into());
                            ui.add(egui::DragValue::new(&mut r.height).speed(10.0).range(100.0..=20_000.0).clamp_existing_to_range(false).suffix(" mm"));
                            ui.end_row();
                            row(ui, tr("Material").into());
                            let current = lps::rod_material(r);
                            material_combo(ui, ("rodmat", id), &mut r.material, current);
                            ui.end_row();
                            row(ui, tr("Diameter").into());
                            ui.add(egui::DragValue::new(&mut r.diameter).speed(0.5).range(8.0..=40.0).clamp_existing_to_range(false).suffix(" mm"));
                            ui.end_row();
                            row(ui, tr("Mounting").into());
                            ui.horizontal(|ui| {
                                ui.selectable_value(&mut r.base, panel::RodBase::Holder, tr("Rod holder"));
                                ui.selectable_value(&mut r.base, panel::RodBase::ConcreteBase, tr("Concrete base"));
                            });
                            ui.end_row();
                            row(ui, tr("Part").into());
                            let auto = auto_rods.iter().find(|a| a.0 == id).map_or("", |a| a.1.as_str());
                            part_combo(ui, ("rodpart", id), &mut r.part, auto, &air_rods);
                            ui.end_row();
                        });
                        ui.add_space(4.0);
                        if icons::text_button(ui, Icon::Delete, tr("Delete air-termination rod")).clicked() {
                            remove = true;
                        }
                        *lp = lps::checked(lp.clone());
                    }
                }
            });
        });
        let b = &mut self.session.prj.legacy_mut().layout.buildings[bi];
        if remove {
            match owner {
                Owner::Electrode(id) => b.electrodes.retain(|e| e.id != id),
                Owner::Lightning => b.lightning = None,
                Owner::AirRod(id) => {
                    if let Some(lp) = b.lightning.as_mut() {
                        lp.rods.retain(|r| r.id != id);
                    }
                }
            }
            self.panel_ui.selected_earthing = None;
        }
        if !open {
            self.panel_ui.selected_earthing = None;
        }
    }
}
