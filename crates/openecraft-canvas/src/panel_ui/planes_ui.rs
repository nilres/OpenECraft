//! The mounting planes of a cabinet in the layout ([`openecraft_core::panel::planes`]):
//! the menu that shows their sides and adds them (Layout space › View › Mounting
//! planes) and their properties among those of the enclosure.

use super::{PanelUi, View};
use openecraft_core::model::Project;
use openecraft_core::panel::{self, DoorHinge, Face, PlaneKind, PLANE_BASES};
use openecraft_i18n::{tr, tr_fmt};
use openecraft_ui::icons::{self, Icon};

/// Title of the button that adds a plane of a kind.
fn new_title(kind: PlaneKind) -> &'static str {
    match kind {
        PlaneKind::Plate => tr("New plate on stand-offs"),
        PlaneKind::Partition => tr("New partition"),
        PlaneKind::SwingFrame => tr("New swing frame"),
    }
}

impl PanelUi {
    /// Adds a plane of `kind` to the cabinet shown and shows its front: a plate
    /// parallel to the face shown (where a plane can be parallel to it), a partition
    /// parallel to the wall shown, otherwise to the left side.
    pub fn add_plane(&mut self, prj: &mut Project, kind: PlaneKind) -> Option<u64> {
        let ei = self.enclosure_index(prj)?;
        let e = &prj.layout.enclosures[ei];
        let base = match (kind, self.face) {
            (PlaneKind::Partition, f) if f != Face::Plate && PLANE_BASES.contains(&f) => f,
            (PlaneKind::Partition, _) => Face::Left,
            (PlaneKind::Plate, f) if PLANE_BASES.contains(&f) => f,
            _ => Face::Plate,
        };
        match panel::add_plane(prj, ei, panel::default_plane(e, kind, base)) {
            Ok(id) => {
                self.front_face(Face::Plane(id, 0), false);
                self.status = tr_fmt!("{} added", prj.layout.enclosures[ei].face_title(Face::Plane(id, 0)));
                Some(id)
            }
            Err(msg) => {
                self.status = msg;
                None
            }
        }
    }

    /// Removes a plane of the cabinet shown with what is mounted on it; the mounting
    /// plate is shown where one of its sides was.
    pub fn remove_plane(&mut self, prj: &mut Project, id: u64) {
        let Some(ei) = self.enclosure_index(prj) else { return };
        let e = &mut prj.layout.enclosures[ei];
        let name = panel::plane(e, id).map(|pl| pl.name.clone()).unwrap_or_default();
        if panel::remove_plane(e, id) {
            if matches!(self.face, Face::Plane(shown, _) if shown == id) {
                self.show_face(Face::Plate, false);
            }
            self.selection.retain(|s| prj.layout.enclosures[ei].item(*s).is_some());
            self.status = tr_fmt!("{} removed", name);
        }
    }

    /// The mounting planes of the cabinet shown (Layout space › View › Mounting
    /// planes): their sides to show, and new planes.
    pub fn planes_menu(&mut self, ui: &mut egui::Ui, prj: &mut Project) {
        let Some(ei) = self.enclosure_index(prj).filter(|&i| !prj.layout.enclosures[i].is_room() && !prj.layout.enclosures[i].is_assembly()) else {
            ui.weak(tr("Choose a cabinet first: mounting planes divide its inside."));
            return;
        };
        let e = &prj.layout.enclosures[ei];
        for f in panel::plane_faces(e) {
            if ui.selectable_label(self.face == f && self.view == View::Front, e.face_title(f)).clicked() {
                self.front_face(f, false);
                ui.close();
            }
        }
        if !e.planes.is_empty() {
            ui.separator();
        }
        for kind in PlaneKind::ALL {
            if icons::text_button(ui, Icon::Plus, new_title(kind)).clicked() {
                self.add_plane(prj, kind);
                ui.close();
            }
        }
        if let Some(pl) = panel::plane_of(&prj.layout.enclosures[ei], self.face) {
            let id = pl.id;
            ui.separator();
            if icons::text_button(ui, Icon::Delete, &tr_fmt!("Remove {}", pl.name)).on_hover_text(tr("Removes the mounting plane with everything mounted on it")).clicked() {
                self.remove_plane(prj, id);
                ui.close();
            }
        }
    }

    /// The mounting planes among the properties of cabinet `ei`: name, kind, place,
    /// size and parts of each, its sides to show, and new planes.
    #[allow(clippy::too_many_lines)]
    pub(super) fn planes_section(&mut self, ui: &mut egui::Ui, prj: &mut Project, ei: usize) {
        let e = &prj.layout.enclosures[ei];
        if e.is_room() || e.is_assembly() {
            return;
        }
        egui::CollapsingHeader::new(tr("Mounting planes")).id_salt("planes").show(ui, |ui| {
            let mut remove = None;
            let mut show = None;
            for k in 0..prj.layout.enclosures[ei].planes.len() {
                let e = &prj.layout.enclosures[ei];
                let before = e.planes[k].clone();
                let mut pl = before.clone();
                let sides = [0, 1].map(|s| (Face::Plane(pl.id, s), e.face_title(Face::Plane(pl.id, s))));
                let (bw, bh) = e.face_size(pl.base);
                let room = e.face_room(pl.base);
                ui.push_id(pl.id, |ui| {
                    egui::Grid::new("plane").num_columns(2).show(ui, |ui| {
                        ui.label(tr("Name"));
                        ui.text_edit_singleline(&mut pl.name);
                        ui.end_row();
                        ui.label(tr("Kind"));
                        egui::ComboBox::from_id_salt("kind").selected_text(pl.kind.title()).show_ui(ui, |ui| {
                            for kind in PlaneKind::ALL {
                                ui.selectable_value(&mut pl.kind, kind, kind.title());
                            }
                        });
                        ui.end_row();
                        ui.label(tr("Parallel to"));
                        ui.add_enabled_ui(pl.kind != PlaneKind::SwingFrame, |ui| {
                            egui::ComboBox::from_id_salt("base").selected_text(pl.base.title()).show_ui(ui, |ui| {
                                for f in PLANE_BASES {
                                    ui.selectable_value(&mut pl.base, f, f.title());
                                }
                            });
                        })
                        .response
                        .on_hover_text(tr("The face of the cabinet the sheet is parallel to: its place and its distance are measured on and from that face"));
                        ui.end_row();
                        ui.label(tr("Left / top edge"));
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(&mut pl.x).speed(1.0).range(-50.0..=bw.max(10.0)).clamp_existing_to_range(false).suffix(" mm"));
                            ui.add(egui::DragValue::new(&mut pl.y).speed(1.0).range(-50.0..=bh.max(10.0)).clamp_existing_to_range(false).suffix(" mm"));
                        });
                        ui.end_row();
                        ui.label(tr("Width × height"));
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(&mut pl.w).speed(1.0).range(10.0..=5000.0).clamp_existing_to_range(false));
                            ui.add(egui::DragValue::new(&mut pl.h).speed(1.0).range(10.0..=5000.0).clamp_existing_to_range(false));
                        });
                        ui.end_row();
                        ui.label(tr("Distance"));
                        ui.add(egui::DragValue::new(&mut pl.distance).speed(1.0).range(0.0..=(room + before.distance).max(10.0)).clamp_existing_to_range(false).suffix(" mm"))
                            .on_hover_text(tr("Distance of the sheet from the face it is parallel to: the length of the stand-offs of a plate"));
                        ui.end_row();
                        ui.label(tr("Thickness"));
                        ui.add(egui::DragValue::new(&mut pl.thickness).speed(0.1).range(0.5..=50.0).clamp_existing_to_range(false).suffix(" mm"));
                        ui.end_row();
                        ui.label(tr("Part"));
                        ui.text_edit_singleline(&mut pl.part);
                        ui.end_row();
                        if pl.kind == PlaneKind::Plate {
                            ui.label(tr("Stand-offs"));
                            ui.horizontal(|ui| {
                                let auto = openecraft_core::parts::mechanics::plate_standoff_number(pl.distance).unwrap_or_default();
                                ui.add(egui::TextEdit::singleline(&mut pl.standoff).desired_width(110.0).hint_text(auto))
                                    .on_hover_text(tr("Part number of the stand-offs for the bill of materials; empty: the stand-off of the catalog as long as the distance"));
                                ui.weak(format!("{} ×", panel::standoff_points(&pl).len()));
                            });
                            ui.end_row();
                        }
                        if pl.kind == PlaneKind::SwingFrame {
                            ui.label(tr("Hinge"));
                            ui.horizontal(|ui| {
                                for (hinge, title) in [(DoorHinge::Left, tr("Left")), (DoorHinge::Right, tr("Right"))] {
                                    ui.selectable_value(&mut pl.hinge, hinge, title);
                                }
                            })
                            .response
                            .on_hover_text(tr("Edge the swing frame is hinged at, seen from the front: its wires cross to the cabinet there"));
                            ui.end_row();
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        for (face, title) in &sides {
                            if ui.selectable_label(self.face == *face && self.view == View::Front, title).clicked() {
                                show = Some(*face);
                            }
                        }
                        if icons::button(ui, Icon::Delete, tr("Remove the mounting plane with everything mounted on it")).clicked() {
                            remove = Some(pl.id);
                        }
                    });
                });
                ui.separator();
                // A name the cabinet has not: an empty or a taken one stays as it was.
                let e = &mut prj.layout.enclosures[ei];
                if pl.name.trim().is_empty() || e.planes.iter().any(|x| x.id != pl.id && x.name == pl.name) {
                    pl.name = before.name.clone();
                }
                panel::normalize_plane(&mut pl);
                if pl != before {
                    e.planes[k] = pl;
                    panel::apply_anchors(e);
                }
            }
            ui.horizontal_wrapped(|ui| {
                for kind in PlaneKind::ALL {
                    if icons::text_button(ui, Icon::Plus, new_title(kind)).clicked() {
                        self.add_plane(prj, kind);
                    }
                }
            });
            if let Some(face) = show {
                self.front_face(face, false);
            }
            if let Some(id) = remove {
                self.remove_plane(prj, id);
            }
        });
    }
}
