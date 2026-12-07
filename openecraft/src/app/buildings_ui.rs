//! Buildings pane, in tabs: the plot with its boundary and reference point, freestanding
//! PV arrays and the links between buildings; a building with its levels, the rooms on
//! them, shafts and stairs; its roofs (with roof windows and PV arrays); its earthing
//! and lightning protection; the floor plans on paper under its levels; the electrical
//! installation of a level. Each tab shows the site plan of all of them ([`openecraft_core::panel::plot`], [`openecraft_core::panel::buildings`],
//! [`openecraft_core::panel::stairs`], [`openecraft_core::panel::roofs`],
//! [`openecraft_core::panel::solar`]).

use super::App;
use crate::panel_ui::SiteTool;
use egui::RichText;
use openecraft_core::model::{PageKind, Project};
use openecraft_core::parts::vec3;
use openecraft_core::panel::solar::strings;
use openecraft_core::panel::{self, buildings as bld, earthing, lightning, plot, roofs, solar, stairs, ElectrodeKind, GeoReference, LinkKind, Opening, PvMounting, RoofShape, StairKind, Turn};
use openecraft_i18n::{tr, tr_fmt};
use openecraft_ui::icons::{self, Icon};
use std::collections::HashMap;

/// The tabs of the Buildings pane.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Tab {
    #[default]
    Site,
    Building,
    Roofs,
    Earthing,
    FloorPlan,
    Installation,
}

impl Tab {
    const ALL: [Tab; 6] = [Tab::Site, Tab::Building, Tab::Roofs, Tab::Earthing, Tab::FloorPlan, Tab::Installation];

    fn title(self) -> &'static str {
        match self {
            Tab::Site => tr("Site"),
            Tab::Building => tr("Building"),
            Tab::Roofs => tr("Roofs"),
            Tab::Earthing => tr("Earthing"),
            Tab::FloorPlan => tr("Floor plan on paper"),
            Tab::Installation => tr("Electrical installation"),
        }
    }

    /// What the tab is about, as its tooltip.
    fn tip(self) -> &'static str {
        match self {
            Tab::Site => tr("The plot with its boundary and reference point, freestanding PV arrays and the links between buildings"),
            Tab::Building => tr("The building with its levels, shafts and stairs"),
            Tab::Roofs => tr("The roofs of the building with their windows and PV arrays"),
            Tab::Earthing => tr("Earthing and lightning protection"),
            Tab::FloorPlan => tr("A scan or drawing under a level, its scale and the rooms found in it"),
            Tab::Installation => tr("Socket outlets, switches, lights and heating elements of a level and their circuits"),
        }
    }
}

#[derive(Default)]
pub struct BuildingsUi {
    pub open: bool,
    /// The tab shown.
    tab: Tab,
    /// Index of the building shown.
    sel: usize,
    /// Level shown in the site plan (id), 0 for all levels.
    level: u64,
    /// The building entries of a new link.
    link: (u64, u64),
    kind: LinkKind,
    status: String,
    /// Kind of a new stair and shape of a new roof.
    stair_kind: StairKind,
    roof_shape: RoofShape,
    /// The floor plans on paper under the levels.
    pub(super) floor: super::floor_plan_ui::FloorPlanUi,
    /// The installation of the level shown.
    inst: super::installation_ui::InstallationUi,
}

/// A part to choose: its number, description and size (width, height, depth).
struct Choice {
    number: String,
    description: String,
    subgroup: String,
    size: [f32; 3],
}

/// The parts of the project and of the built-in catalog of one of `subgroups`.
fn choices(prj: &Project, subgroups: &[&str]) -> Vec<Choice> {
    let mut out: Vec<Choice> = Vec::new();
    for p in prj.parts.iter().chain(openecraft_core::parts::catalog()) {
        if subgroups.contains(&p.subgroup.as_str()) && !out.iter().any(|c| c.number == p.number) {
            out.push(Choice { number: p.number.clone(), description: p.description.clone(), subgroup: p.subgroup.clone(), size: [p.width, p.height, p.depth] });
        }
    }
    out
}

/// What the PV arrays show besides their own data: the parts to choose, the inverters,
/// and per array (its id) its power and the values of its strings.
struct PvView {
    modules: Vec<Choice>,
    systems: Vec<Choice>,
    inverters: Vec<String>,
    /// The earthing and equipotential bonding busbars and the generator junction boxes
    /// (devices).
    busbars: Vec<String>,
    junction_boxes: Vec<String>,
    powers: HashMap<u64, String>,
    strings: HashMap<u64, Vec<String>>,
}

impl PvView {
    fn of(prj: &Project) -> PvView {
        let d = &prj.layout.pv_design;
        let arrays = solar::all_arrays(&prj.layout);
        let power = |a: &panel::PvArray| match solar::peak_power(prj, a) {
            Some(kw) => tr_fmt!("{} modules, {} kWp", solar::module_count(a), format!("{kw:.2}")),
            None => tr_fmt!("{} modules", solar::module_count(a)),
        };
        let values = |a: &panel::PvArray| {
            let m = strings::module_data(prj, &a.module);
            a.strings
                .iter()
                .map(|s| match m {
                    Some(m) => {
                        let v = strings::values(&m, d, s);
                        let f = |x: f32| format!("{x:.0}");
                        tr_fmt!("U {} / {} / {} V, I {} A, {} kWp", f(v.voc_max), f(v.vmp_mean), f(v.vmp_min), format!("{:.1}", v.imp), format!("{:.2}", v.power / 1000.0))
                    }
                    None => tr("no electrical data of the module").to_string(),
                })
                .collect()
        };
        PvView {
            modules: choices(prj, &["PV module"]),
            systems: choices(prj, &[solar::Role::Rail.subgroup(), solar::Role::Base.subgroup(), solar::Role::Post.subgroup()]),
            inverters: strings::inverters(prj),
            busbars: solar::cabling::earthing_busbars(prj),
            junction_boxes: solar::cabling::junction_boxes(prj),
            powers: arrays.iter().map(|(_, _, a)| (a.id, power(a))).collect(),
            strings: arrays.iter().map(|(_, _, a)| (a.id, values(a))).collect(),
        }
    }
}

/// The strings of a PV array: modules in series and in parallel, inverter and tracker,
/// their values; whether a string is to be added.
fn pv_strings(ui: &mut egui::Ui, a: &mut panel::PvArray, inverters: &[String], values: &[String]) -> bool {
    let mut add = false;
    ui.horizontal_wrapped(|ui| {
        ui.add_space(28.0);
        ui.label(RichText::new(tr("Strings")).weak());
        if icons::text_button(ui, Icon::Plus, tr("String")).on_hover_text(tr("The modules no string takes yet in series, on the first inverter")).clicked() {
            add = true;
        }
    });
    let mut gone = None;
    let id = a.id;
    for (s_k, s) in a.strings.iter_mut().enumerate() {
        ui.horizontal_wrapped(|ui| {
            ui.add_space(42.0);
            ui.add(egui::TextEdit::singleline(&mut s.name).desired_width(30.0));
            ui.add(egui::DragValue::new(&mut s.series).range(1..=200).clamp_existing_to_range(false).suffix(" ×")).on_hover_text(tr("Modules in series"));
            ui.add(egui::DragValue::new(&mut s.parallel).range(1..=50).clamp_existing_to_range(false)).on_hover_text(tr("Strings of this kind in parallel"));
            let shown = if s.inverter.is_empty() { tr("No inverter").to_string() } else { s.inverter.clone() };
            egui::ComboBox::from_id_salt(("bldpvstring", id, s_k)).selected_text(shown).width(90.0).show_ui(ui, |ui| {
                ui.selectable_value(&mut s.inverter, String::new(), tr("No inverter"));
                for t in inverters {
                    ui.selectable_value(&mut s.inverter, t.clone(), t.as_str());
                }
            })
            .response
            .on_hover_text(tr("Inverter or charge controller (devices with PV input data)"));
            ui.add(egui::DragValue::new(&mut s.mppt).range(1..=64).clamp_existing_to_range(false).prefix("MPPT ")).on_hover_text(tr("Its MPP tracker (input), from 1"));
            ui.label(values.get(s_k).map_or("", String::as_str)).on_hover_text(tr("Highest voltage (open circuit at the lowest temperature), mean and lowest voltage (at maximum power at the mean and the highest temperature), current at maximum power, peak power"));
            if icons::button(ui, Icon::Delete, tr("Delete string")).clicked() {
                gone = Some(s_k);
            }
        });
        *s = strings::checked_string(s.clone());
    }
    if let Some(s_k) = gone {
        a.strings.remove(s_k);
    }
    add
}

/// The PV arrays of a roof or (`freestanding`) of the plot: place, modules, mounting,
/// mounting system and strings of each; the array to add a string to when asked.
fn pv_arrays(ui: &mut egui::Ui, arrays: &mut Vec<panel::PvArray>, freestanding: bool, view: &PvView) -> Option<usize> {
    let mut gone = None;
    let mut add_string = None;
    for (a_k, a) in arrays.iter_mut().enumerate() {
        let (delete, add) = pv_array(ui, a, freestanding, view);
        if delete {
            gone = Some(a_k);
        }
        if add {
            add_string = Some(a_k);
        }
    }
    if let Some(a_k) = gone {
        arrays.remove(a_k);
    }
    add_string
}

/// A PV array on a roof or (`freestanding`) on the plot: place, modules, mounting,
/// mounting system, earthing and strings; whether it is to be deleted and whether a
/// string is to be added.
#[allow(clippy::too_many_lines)]
fn pv_array(ui: &mut egui::Ui, a: &mut panel::PvArray, freestanding: bool, view: &PvView) -> (bool, bool) {
    let id = a.id;
    let (modules, systems) = (&view.modules, &view.systems);
    let mut gone = false;
    ui.horizontal_wrapped(|ui| {
        ui.add_space(14.0);
        ui.add(egui::TextEdit::singleline(&mut a.name).desired_width(40.0));
        if freestanding {
            ui.label(tr(PvMounting::Ground.title()));
        } else {
            egui::ComboBox::from_id_salt(("bldpvmount", id)).selected_text(tr(a.mounting.title())).show_ui(ui, |ui| {
                for m in PvMounting::ROOF {
                    ui.selectable_value(&mut a.mounting, m, tr(m.title()));
                }
            });
        }
        egui::ComboBox::from_id_salt(("bldpvmodule", id)).selected_text(a.module.as_str()).width(170.0).show_ui(ui, |ui| {
            for c in modules {
                if ui.selectable_label(a.module == c.number, c.number.as_str()).on_hover_text(c.description.as_str()).clicked() {
                    a.module = c.number.clone();
                    if c.size[0] > 0.0 && c.size[1] > 0.0 {
                        (a.module_width, a.module_length) = (c.size[0].min(c.size[1]), c.size[0].max(c.size[1]));
                    }
                    if c.size[2] > 0.0 {
                        a.module_height = c.size[2];
                    }
                }
            }
        })
        .response
        .on_hover_text(tr("Module part; its size comes from the part"));
        ui.label(view.powers.get(&id).map_or("", String::as_str));
        if icons::button(ui, Icon::Delete, tr("Delete PV array")).clicked() {
            gone = true;
        }
    });
    let ground = a.mounting == PvMounting::Ground;
    ui.horizontal_wrapped(|ui| {
        ui.add_space(28.0);
        ui.add(egui::DragValue::new(&mut a.x).speed(10.0).prefix("x ").suffix(" mm"));
        let middle = if freestanding { tr("Middle of the PV array in the plant") } else { tr("Middle of the PV array in the floor plan of the building") };
        ui.add(egui::DragValue::new(&mut a.z).speed(10.0).prefix("z ").suffix(" mm")).on_hover_text(middle);
        ui.add(egui::DragValue::new(&mut a.columns).range(1..=200).clamp_existing_to_range(false).suffix(" ×")).on_hover_text(tr("Modules side by side in a row"));
        if ground {
            ui.add(egui::DragValue::new(&mut a.stack).range(1..=10).clamp_existing_to_range(false).suffix(" ×")).on_hover_text(tr("Modules on top of each other on a table"));
            ui.add(egui::DragValue::new(&mut a.rows).range(1..=100).clamp_existing_to_range(false)).on_hover_text(tr("Rows of tables behind each other"));
        } else {
            ui.add(egui::DragValue::new(&mut a.rows).range(1..=100).clamp_existing_to_range(false)).on_hover_text(tr("Rows of modules (east-west: rows of pairs)"));
        }
        ui.checkbox(&mut a.landscape, tr("landscape")).on_hover_text(tr("The long side of the modules along the rows"));
    });
    ui.horizontal_wrapped(|ui| {
        ui.add_space(28.0);
        if a.mounting.is_tilted() {
            ui.label(tr("Tilt"));
            ui.add(egui::DragValue::new(&mut a.tilt).speed(0.5).range(0.0..=60.0).clamp_existing_to_range(false).suffix(" °"));
            ui.label(tr("Facing"));
            ui.add(egui::DragValue::new(&mut a.azimuth).speed(1.0).suffix(" °")).on_hover_text(tr("Direction the modules face, counter-clockwise seen from above (0: towards the front)"));
            ui.label(tr("Row distance"));
            ui.add(egui::DragValue::new(&mut a.row_gap).speed(10.0).range(0.0..=20_000.0).clamp_existing_to_range(false).suffix(" mm")).on_hover_text(tr("From row to row; 0: free of shade in winter"));
            if ground {
                ui.label(tr("Lower edge"));
                ui.add(egui::DragValue::new(&mut a.clearance).speed(10.0).range(300.0..=5000.0).clamp_existing_to_range(false).suffix(" mm")).on_hover_text(tr("Height of the lower edge of the modules above the ground"));
                ui.label(tr("Post distance"));
                ui.add(egui::DragValue::new(&mut a.span).speed(10.0).range(300.0..=3000.0).clamp_existing_to_range(false).suffix(" mm")).on_hover_text(tr("Greatest distance of the posts along a table"));
            } else {
                ui.label(tr("Ballast"));
                ui.add(egui::DragValue::new(&mut a.ballast).speed(0.5).range(0.0..=500.0).clamp_existing_to_range(false).suffix(" kg")).on_hover_text(tr("Ballast per module"));
            }
        } else {
            ui.label(tr("Hook distance"));
            ui.add(egui::DragValue::new(&mut a.span).speed(10.0).range(300.0..=3000.0).clamp_existing_to_range(false).suffix(" mm")).on_hover_text(tr("Greatest distance of the roof hooks along a rail"));
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.add_space(28.0);
        ui.label(tr("Mounting system"));
        let main = a.mounting.main_role();
        let shown = if a.system.is_empty() { tr("Generic").to_string() } else { a.system.clone() };
        let hint = if ground { tr("The post; its accessories are the table beams, rails and clamps") } else { tr("The rail or mounting base; its accessories are the hooks, clamps and ballast") };
        egui::ComboBox::from_id_salt(("bldpvsystem", id)).selected_text(shown).width(150.0).show_ui(ui, |ui| {
            ui.selectable_value(&mut a.system, String::new(), tr("Generic"));
            for c in systems.iter().filter(|c| c.subgroup == main.subgroup()) {
                ui.selectable_value(&mut a.system, c.number.clone(), c.number.as_str()).on_hover_text(c.description.as_str());
            }
        })
        .response
        .on_hover_text(hint);
        ui.label(tr("Device"));
        ui.add(egui::TextEdit::singleline(&mut a.device).desired_width(90.0)).on_hover_text(tr("Device (PV generator) the modules belong to; its parts then count them in the bill of materials"));
    });
    ui.horizontal_wrapped(|ui| {
        ui.add_space(28.0);
        ui.label(tr("Earthing busbar"));
        let shown = if a.earthing.is_empty() { tr("None").to_string() } else { a.earthing.clone() };
        egui::ComboBox::from_id_salt(("bldpvearth", id)).selected_text(shown).width(120.0).show_ui(ui, |ui| {
            ui.selectable_value(&mut a.earthing, String::new(), tr("None"));
            for t in &view.busbars {
                ui.selectable_value(&mut a.earthing, t.clone(), t.as_str());
            }
        })
        .response
        .on_hover_text(tr("Device the earthing conductor of the mounting runs to (earthing or equipotential bonding busbar); empty: none"));
        ui.label(tr("Generator junction box"));
        let shown = if a.combiner.is_empty() { tr("None").to_string() } else { a.combiner.clone() };
        egui::ComboBox::from_id_salt(("bldpvgak", id)).selected_text(shown).width(120.0).show_ui(ui, |ui| {
            ui.selectable_value(&mut a.combiner, String::new(), tr("None"));
            for t in &view.junction_boxes {
                ui.selectable_value(&mut a.combiner, t.clone(), t.as_str());
            }
        })
        .response
        .on_hover_text(tr("Generator junction box (device) the strings run to, from there a DC main cable to each inverter; empty: none"));
    });
    let values = view.strings.get(&id).map_or(&[][..], Vec::as_slice);
    let add = pv_strings(ui, a, &view.inverters, values);
    *a = solar::checked_array(a.clone());
    (gone, add)
}

/// The cell temperatures the strings of all PV arrays are designed for.
fn pv_design_row(ui: &mut egui::Ui, prj: &mut Project) {
    let d = &mut prj.layout.pv_design;
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(tr("Cell temperatures of the strings")).weak());
        ui.add(egui::DragValue::new(&mut d.t_min).speed(0.5).range(-60.0..=40.0).clamp_existing_to_range(false).suffix(" °C")).on_hover_text(tr("Lowest: the highest open-circuit voltage"));
        ui.add(egui::DragValue::new(&mut d.t_mean).speed(0.5).range(-40.0..=70.0).clamp_existing_to_range(false).suffix(" °C")).on_hover_text(tr("Mean: typical operation"));
        ui.add(egui::DragValue::new(&mut d.t_max).speed(0.5).range(0.0..=110.0).clamp_existing_to_range(false).suffix(" °C")).on_hover_text(tr("Highest: the lowest voltage"));
    });
    d.t_mean = d.t_mean.clamp(d.t_min, d.t_max.max(d.t_min));
}

/// The freestanding PV arrays on the plot (rows of tables on posts), each with its
/// strings; the tool of the site plan to choose.
fn ground_section(ui: &mut egui::Ui, prj: &mut Project) -> Option<SiteTool> {
    let mut tool = None;
    let view = PvView::of(prj);
    egui::CollapsingHeader::new(RichText::new(tr("Freestanding PV arrays")).strong()).id_salt("bldgroundpv").default_open(true).show(ui, |ui| {
        let mut add = false;
        ui.horizontal_wrapped(|ui| {
            if icons::text_button(ui, Icon::Plus, tr("PV array")).on_hover_text(tr("Rows of tilted tables on posts in front of what stands in the plant, facing the front; move it to its place")).clicked() {
                add = true;
            }
            if icons::text_button(ui, Icon::Pin, tr("Place in the site plan")).on_hover_text(tr("Click where the middle of a freestanding PV array goes in the site plan")).clicked() {
                tool = Some(SiteTool::PvArray);
            }
        });
        if prj.layout.plot.solar.is_empty() {
            ui.weak(tr("No freestanding PV array yet: rows of tilted tables on rammed posts on the plot."));
        }
        let string = pv_arrays(ui, &mut prj.layout.plot.solar, true, &view);
        if add {
            let _ = solar::add_ground_array(prj, None);
        }
        if let Some(index) = string {
            let _ = strings::add_string(prj, solar::ArrayRef { roof: None, index });
        }
        // The temperatures here unless the roofs show them.
        let on_roofs = prj.layout.buildings.iter().flat_map(|b| &b.roofs).any(|r| !r.solar.is_empty());
        if !on_roofs && !prj.layout.plot.solar.is_empty() {
            pv_design_row(ui, prj);
        }
    });
    tool
}

/// The earth electrodes of a building (foundation and ring earth electrodes, earth
/// rods) and its lightning protection system with its class, down conductors and
/// air-termination rods.
#[allow(clippy::too_many_lines)]
fn earthing_section(ui: &mut egui::Ui, prj: &mut Project, bi: usize) {
    let poses = panel::site_poses(prj);
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(tr("Earthing and lightning protection")).strong());
        for kind in ElectrodeKind::ALL {
            if icons::text_button(ui, Icon::Plus, tr(kind.title())).clicked() {
                let _ = earthing::add_electrode(prj, bi, kind, None);
            }
        }
    });
    let busbars = solar::cabling::earthing_busbars(prj);
    let lengths: Vec<f32> = prj.layout.buildings[bi].electrodes.iter().map(|e| earthing::length(&earthing::paths(prj, &poses, bi, e))).collect();
    let b = &mut prj.layout.buildings[bi];
    if b.electrodes.is_empty() {
        ui.weak(tr("No earth electrode yet: a foundation earth electrode in the foundation slab, a ring earth electrode round the walls or earth rods."));
    }
    let mut remove = None;
    for (k, e) in b.electrodes.iter_mut().enumerate() {
        ui.horizontal_wrapped(|ui| {
            ui.add_space(14.0);
            ui.add(egui::TextEdit::singleline(&mut e.name).desired_width(30.0));
            ui.label(tr(e.kind.title()));
            match e.kind {
                ElectrodeKind::Rod => {
                    ui.add(egui::DragValue::new(&mut e.x).speed(10.0).prefix("x ").suffix(" mm"));
                    ui.add(egui::DragValue::new(&mut e.z).speed(10.0).prefix("z ").suffix(" mm"));
                    ui.add(egui::DragValue::new(&mut e.length).speed(10.0).range(500.0..=30_000.0).clamp_existing_to_range(false).suffix(" mm")).on_hover_text(tr("Length of the rod"));
                    ui.add(egui::DragValue::new(&mut e.depth).speed(10.0).range(0.0..=5000.0).clamp_existing_to_range(false).suffix(" mm")).on_hover_text(tr("Depth of its top below the ground"));
                }
                ElectrodeKind::Ring => {
                    ui.add(egui::DragValue::new(&mut e.distance).speed(10.0).range(0.0..=10_000.0).clamp_existing_to_range(false).suffix(" mm")).on_hover_text(tr("How far outside the outer walls"));
                    ui.add(egui::DragValue::new(&mut e.depth).speed(10.0).range(0.0..=5000.0).clamp_existing_to_range(false).suffix(" mm")).on_hover_text(tr("Depth below the ground"));
                }
                ElectrodeKind::Foundation => {
                    ui.add(egui::DragValue::new(&mut e.distance).speed(10.0).range(0.0..=10_000.0).clamp_existing_to_range(false).suffix(" mm")).on_hover_text(tr("How far inside the outer walls"));
                    ui.add(egui::DragValue::new(&mut e.mesh).speed(100.0).range(2000.0..=50_000.0).clamp_existing_to_range(false).suffix(" mm")).on_hover_text(tr("Largest mesh"));
                }
            }
            if e.kind != ElectrodeKind::Rod {
                ui.weak(format!("{:.1} m", lengths.get(k).copied().unwrap_or_default() / 1000.0));
            }
            let shown = if e.busbar.is_empty() { tr("No busbar").to_string() } else { e.busbar.clone() };
            egui::ComboBox::from_id_salt(("bldelectrode", k)).selected_text(shown).width(110.0).show_ui(ui, |ui| {
                ui.selectable_value(&mut e.busbar, String::new(), tr("No busbar"));
                for t in &busbars {
                    ui.selectable_value(&mut e.busbar, t.clone(), t.as_str());
                }
            })
            .response
            .on_hover_text(tr("Main earthing busbar (device) it is connected to; empty: none"));
            if icons::button(ui, Icon::Delete, tr("Delete earth electrode")).clicked() {
                remove = Some(k);
            }
        });
        *e = earthing::checked(e.clone());
    }
    if let Some(k) = remove {
        b.electrodes.remove(k);
    }
    // The lightning protection system.
    let mut on = b.lightning.is_some();
    ui.horizontal_wrapped(|ui| {
        if ui.checkbox(&mut on, tr("Lightning protection")).on_hover_text(tr("Air-termination conductors on the ridges and hips (a mesh on flat roofs), down conductors along the outer walls with test joints, ending on the earth electrodes")).changed() {
            b.lightning = on.then(panel::Lightning::default);
        }
        let Some(lp) = b.lightning.as_mut() else { return };
        egui::ComboBox::from_id_salt(("bldlpsclass", bi)).selected_text(tr_fmt!("Class {}", lightning::class_name(lp.class))).show_ui(ui, |ui| {
            for c in 1..=4u8 {
                ui.selectable_value(&mut lp.class, c, tr_fmt!("Class {}", lightning::class_name(c)));
            }
        })
        .response
        .on_hover_text(tr("Class of the lightning protection system: the distance of its down conductors, the mesh of flat roofs and the protection angle"));
        ui.label(tr("Down conductors"));
        ui.add(egui::DragValue::new(&mut lp.down_conductors).range(0..=200).clamp_existing_to_range(false)).on_hover_text(tr("Number of down conductors (0: as many as the class needs for the walls)"));
        if icons::text_button(ui, Icon::Plus, tr("Air-termination rod")).on_hover_text(tr("On the roof, joined to the air-termination conductors; move it to its place")).clicked() {
            let middle = b.roofs.first().map_or([0.0, 0.0], |r| [r.x + r.width / 2.0, r.z + r.depth / 2.0]);
            let id = lp.rods.iter().map(|r| r.id).max().unwrap_or_default() + 1;
            let name = (1..).map(|k| format!("F{k}")).find(|c| !lp.rods.iter().any(|r| &r.name == c)).unwrap_or_default();
            lp.rods.push(panel::AirRod { id, name, x: middle[0], z: middle[1], ..Default::default() });
        }
    });
    let Some(lp) = b.lightning.as_mut() else { return };
    let mut gone = None;
    for (k, r) in lp.rods.iter_mut().enumerate() {
        ui.horizontal_wrapped(|ui| {
            ui.add_space(14.0);
            ui.add(egui::TextEdit::singleline(&mut r.name).desired_width(30.0));
            ui.add(egui::DragValue::new(&mut r.x).speed(10.0).prefix("x ").suffix(" mm"));
            ui.add(egui::DragValue::new(&mut r.z).speed(10.0).prefix("z ").suffix(" mm"));
            ui.add(egui::DragValue::new(&mut r.height).speed(10.0).range(100.0..=20_000.0).clamp_existing_to_range(false).suffix(" mm")).on_hover_text(tr("Height of the rod above the covering"));
            if icons::button(ui, Icon::Delete, tr("Delete air-termination rod")).clicked() {
                gone = Some(k);
            }
        });
    }
    if let Some(k) = gone {
        lp.rods.remove(k);
    }
    *lp = lightning::checked(lp.clone());
    if let Some(g) = lightning::geometry(prj, &poses, bi) {
        let len = (g.length(lightning::LpsKind::AirTermination) + g.length(lightning::LpsKind::Roof) + g.length(lightning::LpsKind::Down)) / 1000.0;
        ui.weak(tr_fmt!("{} down conductors with test joints, {} m of conductors", g.count(lightning::LpsKind::Down), format!("{len:.1}")));
    }
}

/// The building entries of all rooms: (item id, "room – wall n").
fn entry_choices(prj: &Project) -> Vec<(u64, String)> {
    let layout = &prj.layout;
    panel::rooms(layout)
        .into_iter()
        .flat_map(|ri| {
            let e = &layout.enclosures[ri];
            e.items.iter().filter(|i| i.opening == Opening::Entry).map(move |i| (i.id, format!("{}  {}", e.name, e.face_title(i.face))))
        })
        .collect()
}

fn entry_label(choices: &[(u64, String)], id: u64) -> String {
    choices.iter().find(|c| c.0 == id).map_or_else(|| tr("(none)").to_string(), |c| c.1.clone())
}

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

/// A coordinate reference system shown as the example (an EPSG code, not translated).
const CRS_EXAMPLE: &str = "EPSG:25832";

/// The plot: its name, its boundary (drawn in the site plan) and the reference point
/// with its coordinates; gives the tool of the site plan to choose.
#[allow(clippy::too_many_lines)]
fn plot_section(ui: &mut egui::Ui, prj: &mut Project) -> Option<SiteTool> {
    let mut tool = None;
    let outside: Vec<String> = plot::outside(prj)
        .into_iter()
        .map(|s| match s {
            plot::Standing::Room(i) | plot::Standing::Cabinet(i) => prj.layout.enclosures[i].name.clone(),
            plot::Standing::Roof(bi, k) => format!("{} {}", prj.layout.buildings[bi].name, prj.layout.buildings[bi].roofs[k].name),
            plot::Standing::PvArray(k) => prj.layout.plot.solar[k].name.clone(),
        })
        .collect();
    let p = &mut prj.layout.plot;
    egui::CollapsingHeader::new(RichText::new(tr("Plot")).strong()).id_salt("bldplot").default_open(true).show(ui, |ui| {
        egui::Grid::new("bldplotgrid").num_columns(2).spacing([10.0, 5.0]).show(ui, |ui| {
            ui.label(tr("Name"));
            ui.text_edit_singleline(&mut p.name).on_hover_text(tr("Name of the plot, e.g. the cadastral parcel"));
            ui.end_row();
            ui.label(tr("Boundary"));
            ui.horizontal(|ui| {
                if p.outline.is_empty() {
                    ui.weak(tr("none"));
                } else {
                    ui.label(tr_fmt!("{} corners, {} m², {} m round", p.outline.len(), format!("{:.1}", plot::area(&p.outline)), format!("{:.2}", plot::perimeter(&p.outline))));
                }
                if icons::text_button(ui, Icon::Polygon, tr("Draw")).on_hover_text(tr("Draw the boundary of the plot in the site plan; all buildings have to stay inside it")).clicked() {
                    tool = Some(SiteTool::Boundary);
                }
                if !p.outline.is_empty() && icons::button(ui, Icon::Delete, tr("Remove the boundary")).clicked() {
                    p.outline.clear();
                }
            });
            ui.end_row();
        });
        if !outside.is_empty() {
            ui.colored_label(crate::style::error(), tr_fmt!("Outside the plot boundary: {}", outside.join(", ")));
        }
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr("Reference point")).strong());
            if icons::text_button(ui, Icon::Pin, tr("Place in the site plan")).on_hover_text(tr("Click where it is in the site plan")).clicked() {
                tool = Some(SiteTool::Reference);
            }
            if p.reference.is_none() {
                if icons::text_button(ui, Icon::Plus, tr("At the origin")).on_hover_text(tr("A reference point at the origin of the plant")).clicked() {
                    p.reference = Some(GeoReference::default());
                }
            } else if icons::button(ui, Icon::Delete, tr("Remove the reference point")).clicked() {
                p.reference = None;
            }
        });
        let Some(r) = &mut p.reference else {
            ui.weak(tr("Without a reference point the plant is measured from its origin, north towards the rear."));
            return;
        };
        egui::Grid::new("bldrefgrid").num_columns(2).spacing([10.0, 5.0]).show(ui, |ui| {
            ui.label(tr("Name"));
            ui.text_edit_singleline(&mut r.name).on_hover_text(tr("Name of the point, e.g. a survey point"));
            ui.end_row();
            ui.label(tr("Place in the plant"));
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut r.x).speed(50.0).prefix("x ").suffix(" mm"));
                ui.add(egui::DragValue::new(&mut r.z).speed(50.0).prefix("z ").suffix(" mm"));
                ui.add(egui::DragValue::new(&mut r.y).speed(10.0).prefix("y ").suffix(" mm"));
            })
            .response
            .on_hover_text(tr("Where the point is in the plant; y: its height above the ground level of the plant"));
            ui.end_row();
            ui.label(tr("Easting, northing"));
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut r.easting).speed(0.01).fixed_decimals(3).prefix("E ").suffix(" m"));
                ui.add(egui::DragValue::new(&mut r.northing).speed(0.01).fixed_decimals(3).prefix("N ").suffix(" m"));
            })
            .response
            .on_hover_text(tr("The point's coordinates in the coordinate reference system"));
            ui.end_row();
            ui.label(tr("Height above sea level"));
            ui.add(egui::DragValue::new(&mut r.height).speed(0.01).fixed_decimals(3).suffix(" m"));
            ui.end_row();
            ui.label(tr("Coordinate reference system"));
            ui.add(egui::TextEdit::singleline(&mut r.crs).hint_text(CRS_EXAMPLE).desired_width(140.0));
            ui.end_row();
            ui.label(tr("Grid north"));
            if ui.add(egui::DragValue::new(&mut r.north).speed(0.5).range(-360.0..=360.0).clamp_existing_to_range(false).suffix(" °")).on_hover_text(tr("Direction of grid north, counter-clockwise seen from above from the rear of the plant (-z)")).changed() {
                r.north = r.north.rem_euclid(360.0);
            }
            ui.end_row();
            ui.label(tr("Latitude, longitude"));
            ui.horizontal(|ui| {
                let mut known = r.latitude.is_some() && r.longitude.is_some();
                if ui.checkbox(&mut known, tr("known")).on_hover_text(tr("WGS 84, written into the site of IFC exports")).changed() {
                    (r.latitude, r.longitude) = if known { (Some(0.0), Some(0.0)) } else { (None, None) };
                }
                if let (Some(lat), Some(lon)) = (&mut r.latitude, &mut r.longitude) {
                    ui.add(egui::DragValue::new(lat).speed(0.000_01).range(-90.0..=90.0).clamp_existing_to_range(false).fixed_decimals(7).suffix(" °"));
                    ui.add(egui::DragValue::new(lon).speed(0.000_01).range(-180.0..=180.0).clamp_existing_to_range(false).fixed_decimals(7).suffix(" °"));
                }
            });
            ui.end_row();
            let g = plot::to_geo(r, [0.0; 3]);
            ui.label(tr("Origin of the plant"));
            ui.label(format!("E {:.3}  N {:.3}  {:.3} m", g[0], g[1], g[2]));
            ui.end_row();
        });
    });
    tool
}

fn building_section(ui: &mut egui::Ui, prj: &mut Project, st: &mut BuildingsUi, bi: usize) {
    let mut remove = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new(tr("Building")).strong());
        if icons::button(ui, Icon::Delete, tr("Delete building; its rooms stay where they stand")).clicked() {
            remove = true;
        }
    });
    if remove {
        bld::remove_building(prj, bi);
        st.sel = bi.saturating_sub(1);
        return;
    }
    let b = &mut prj.layout.buildings[bi];
    egui::Grid::new("bldprops").num_columns(2).spacing([10.0, 5.0]).show(ui, |ui| {
        ui.label(tr("Location"));
        ui.text_edit_singleline(&mut b.name);
        ui.end_row();
        ui.label(tr("Description"));
        ui.text_edit_singleline(&mut b.description);
        ui.end_row();
        ui.label(tr("Place in the plant"));
        ui.horizontal(|ui| {
            ui.add(egui::DragValue::new(&mut b.site.x).speed(50.0).prefix("x ").suffix(" mm"));
            ui.add(egui::DragValue::new(&mut b.site.z).speed(50.0).prefix("z ").suffix(" mm"));
            ui.add(egui::DragValue::new(&mut b.site.angle).speed(1.0).range(-360.0..=360.0).clamp_existing_to_range(false).suffix(" °"));
        })
        .response
        .on_hover_text(tr("Origin of the building's floor plan in the plant; its rooms move with it"));
        ui.end_row();
    });
}

#[allow(clippy::too_many_lines)]
fn levels_section(ui: &mut egui::Ui, prj: &mut Project, st: &mut BuildingsUi, bi: usize) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(tr("Levels")).strong());
        if icons::text_button(ui, Icon::Plus, tr("Level on top")).clicked() {
            if let Err(e) = bld::add_level(prj, bi, None, None, None) {
                st.status = e;
            }
        }
        if icons::text_button(ui, Icon::Plus, tr("Basement")).on_hover_text(tr("A level below the lowest one")).clicked() {
            let low = prj.layout.buildings[bi].levels.first().map_or(0.0, |l| l.elevation);
            if let Err(e) = bld::add_level(prj, bi, None, Some(low - bld::LEVEL_HEIGHT), None) {
                st.status = e;
            }
        }
    });
    let free_rooms: Vec<(usize, String)> = panel::rooms(&prj.layout).into_iter().filter(|&r| prj.layout.enclosures[r].level == 0).map(|r| (r, prj.layout.enclosures[r].name.clone())).collect();
    let mut change: Option<(u64, Option<f32>, Option<f32>)> = None;
    let mut remove = None;
    let mut new_room = None;
    let mut put: Option<(usize, u64)> = None;
    let mut take_out = None;
    let levels = prj.layout.buildings[bi].levels.clone();
    egui::Grid::new("bldlevels").num_columns(5).striped(true).spacing([10.0, 4.0]).show(ui, |ui| {
        ui.label(RichText::new(tr("Name")).weak());
        ui.label(RichText::new(tr("Floor above ground")).weak());
        ui.label(RichText::new(tr("Height")).weak());
        ui.label(RichText::new(tr("Rooms")).weak());
        ui.label("");
        ui.end_row();
        for (k, l) in levels.iter().enumerate().rev() {
            // The name is edited in place (designations, not checked while typing).
            ui.add(egui::TextEdit::singleline(&mut prj.layout.buildings[bi].levels[k].name).desired_width(60.0));
            let mut elevation = l.elevation;
            if ui.add(egui::DragValue::new(&mut elevation).speed(50.0).suffix(" mm")).changed() {
                change = Some((l.id, Some(elevation), None));
            }
            let mut height = l.height;
            if ui.add(egui::DragValue::new(&mut height).speed(50.0).range(1000.0..=50_000.0).clamp_existing_to_range(false).suffix(" mm")).changed() {
                change = Some((l.id, None, Some(height)));
            }
            ui.horizontal(|ui| {
                for r in bld::rooms_on(&prj.layout, l.id) {
                    ui.label(prj.layout.enclosures[r].name.as_str());
                    if icons::button(ui, Icon::Close, tr("Take the room out of the building; it stays where it stands")).clicked() {
                        take_out = Some(r);
                    }
                }
                if icons::button(ui, Icon::Wall, tr("New room on this level")).clicked() {
                    new_room = Some(l.id);
                }
                if !free_rooms.is_empty() {
                    egui::ComboBox::from_id_salt(("bldput", l.id)).selected_text(tr("Put a room here")).width(140.0).show_ui(ui, |ui| {
                        for (r, n) in &free_rooms {
                            if ui.selectable_label(false, n.as_str()).clicked() {
                                put = Some((*r, l.id));
                            }
                        }
                    });
                }
            });
            if icons::button(ui, Icon::Delete, tr("Delete level; its rooms stay where they stand")).clicked() {
                remove = Some(l.id);
            }
            ui.end_row();
        }
    });
    let result = if let Some((id, elevation, height)) = change {
        bld::set_level(prj, bi, id, None, elevation, height)
    } else if let Some(id) = remove {
        bld::remove_level(prj, bi, id)
    } else if let Some(level) = new_room {
        let name = panel::free_name(&prj.layout, "+ROOM");
        bld::add_room(prj, &name, Some(level)).map(|_| ())
    } else if let Some((r, level)) = put {
        bld::set_room_level(prj, r, Some(level), None)
    } else if let Some(r) = take_out {
        bld::set_room_level(prj, r, None, None)
    } else {
        Ok(())
    };
    match result {
        Ok(()) if change.is_some() || remove.is_some() || new_room.is_some() || put.is_some() || take_out.is_some() => st.status.clear(),
        Ok(()) => {}
        Err(e) => st.status = e,
    }
    ui.weak(tr("A room on a level stands at its place in the building's floor plan (Layout space › room properties); without one next to the other rooms of the level."));
}

fn shafts_section(ui: &mut egui::Ui, prj: &mut Project, bi: usize) {
    let poses = panel::site_poses(prj);
    ui.horizontal(|ui| {
        ui.label(RichText::new(tr("Shafts")).strong());
        if icons::text_button(ui, Icon::Plus, tr("New shaft")).on_hover_text(tr("Through all levels; move it to its place in the building's floor plan")).clicked() {
            let b = &prj.layout.buildings[bi];
            let (lo, hi) = (b.levels.first().map_or(0, |l| l.id), b.levels.last().map_or(0, |l| l.id));
            let _ = bld::add_shaft(prj, bi, None, 0.0, 0.0, bld::SHAFT_SIZE, bld::SHAFT_SIZE, lo, hi);
        }
    });
    let b = &prj.layout.buildings[bi];
    if b.shafts.is_empty() {
        ui.weak(tr("No shaft yet: cables, tubes and pipes run through shafts from level to level."));
        return;
    }
    let joins: Vec<String> = b.shafts.iter().map(|s| bld::shaft_rooms(prj, &poses, bi, s).into_iter().map(|r| prj.layout.enclosures[r].name.clone()).collect::<Vec<_>>().join(", ")).collect();
    let levels: Vec<(u64, String)> = b.levels.iter().map(|l| (l.id, l.name.clone())).collect();
    let level_name = |id: u64| levels.iter().find(|l| l.0 == id).map_or_else(String::new, |l| l.1.clone());
    let mut remove = None;
    let b = &mut prj.layout.buildings[bi];
    egui::Grid::new("bldshafts").num_columns(6).striped(true).spacing([8.0, 4.0]).show(ui, |ui| {
        for t in [tr("Name"), tr("Place"), tr("Size"), tr("Levels"), tr("Joins"), ""] {
            ui.label(RichText::new(t).weak());
        }
        ui.end_row();
        for (k, s) in b.shafts.iter_mut().enumerate() {
            ui.add(egui::TextEdit::singleline(&mut s.name).desired_width(50.0));
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut s.x).speed(10.0).prefix("x ").suffix(" mm"));
                ui.add(egui::DragValue::new(&mut s.z).speed(10.0).prefix("z ").suffix(" mm"));
            });
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut s.width).speed(10.0).range(100.0..=20_000.0).clamp_existing_to_range(false));
                ui.add(egui::DragValue::new(&mut s.depth).speed(10.0).range(100.0..=20_000.0).clamp_existing_to_range(false).suffix(" mm"));
            });
            ui.horizontal(|ui| {
                for (id_source, value) in [("bot", &mut s.bottom), ("top", &mut s.top)] {
                    egui::ComboBox::from_id_salt(("bldshaft", id_source, k)).selected_text(level_name(*value)).width(60.0).show_ui(ui, |ui| {
                        for (id, n) in &levels {
                            ui.selectable_value(value, *id, n.as_str());
                        }
                    });
                }
            });
            if joins[k].is_empty() {
                ui.colored_label(crate::style::warning(), tr("no rooms"));
            } else {
                ui.label(joins[k].as_str());
            }
            if icons::button(ui, Icon::Delete, tr("Delete shaft")).clicked() {
                remove = Some(k);
            }
            ui.end_row();
        }
    });
    if let Some(k) = remove {
        b.shafts.remove(k);
    }
    // Levels chosen from the top down are turned round.
    let shafts: Vec<_> = b.shafts.clone();
    for (k, s) in shafts.into_iter().enumerate() {
        if let Ok(s) = bld::checked_shaft(b, s) {
            b.shafts[k] = s;
        }
    }
}

/// A choice of a level of building `bi` by its id.
fn level_combo(ui: &mut egui::Ui, id_source: impl std::hash::Hash + std::fmt::Debug, levels: &[(u64, String)], value: &mut u64) {
    let name = levels.iter().find(|l| l.0 == *value).map_or_else(String::new, |l| l.1.clone());
    egui::ComboBox::from_id_salt(id_source).selected_text(name).width(60.0).show_ui(ui, |ui| {
        for (id, n) in levels {
            ui.selectable_value(value, *id, n.as_str());
        }
    });
}

fn stairs_section(ui: &mut egui::Ui, prj: &mut Project, st: &mut BuildingsUi, bi: usize) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(tr("Stairs")).strong());
        egui::ComboBox::from_id_salt("bldstairkind").selected_text(tr(st.stair_kind.title())).show_ui(ui, |ui| {
            for kind in StairKind::ALL {
                ui.selectable_value(&mut st.stair_kind, kind, tr(kind.title()));
            }
        });
        if icons::text_button(ui, Icon::Plus, tr("New stair")).on_hover_text(tr("From the lowest level up to the next one; move it to its place in the building's floor plan")).clicked() {
            let bottom = prj.layout.buildings[bi].levels.first().map_or(0, |l| l.id);
            match stairs::add_stair(prj, bi, st.stair_kind, 0.0, 0.0, bottom, None) {
                Ok(_) => st.status.clear(),
                Err(e) => st.status = e,
            }
        }
    });
    let b = &prj.layout.buildings[bi];
    if b.stairs.is_empty() {
        ui.weak(tr("No stair yet: stairs lead from the floor of one level up to the floor of another."));
        return;
    }
    let levels: Vec<(u64, String)> = b.levels.iter().map(|l| (l.id, l.name.clone())).collect();
    let steps: Vec<String> = b.stairs.iter().map(|s| stairs::geometry(b, s).map_or_else(|| tr("no valid levels").to_string(), |g| tr_fmt!("{} × {} mm", g.risers, format!("{:.0}", g.rise)))).collect();
    let mut remove = None;
    let b = &mut prj.layout.buildings[bi];
    egui::Grid::new("bldstairs").num_columns(7).striped(true).spacing([8.0, 4.0]).show(ui, |ui| {
        for t in [tr("Name"), tr("Kind"), tr("Foot"), tr("Width / going"), tr("Levels"), tr("Risers"), ""] {
            ui.label(RichText::new(t).weak());
        }
        ui.end_row();
        for (k, s) in b.stairs.iter_mut().enumerate() {
            ui.add(egui::TextEdit::singleline(&mut s.name).desired_width(40.0));
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt(("bldstair", k)).selected_text(tr(s.kind.title())).width(120.0).show_ui(ui, |ui| {
                    for kind in StairKind::ALL {
                        ui.selectable_value(&mut s.kind, kind, tr(kind.title()));
                    }
                });
                if s.kind != StairKind::Straight {
                    egui::ComboBox::from_id_salt(("bldstairturn", k)).selected_text(tr(s.turn.title())).width(60.0).show_ui(ui, |ui| {
                        for turn in [Turn::Left, Turn::Right] {
                            ui.selectable_value(&mut s.turn, turn, tr(turn.title()));
                        }
                    });
                }
            });
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut s.x).speed(10.0).prefix("x ").suffix(" mm"));
                ui.add(egui::DragValue::new(&mut s.z).speed(10.0).prefix("z ").suffix(" mm"));
                ui.add(egui::DragValue::new(&mut s.angle).speed(1.0).range(-360.0..=360.0).clamp_existing_to_range(false).suffix(" °"));
            })
            .response
            .on_hover_text(tr("Middle of the front edge of the lowest step in the building's floor plan, and the direction of the first flight"));
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut s.width).speed(10.0).range(500.0..=5000.0).clamp_existing_to_range(false));
                ui.add(egui::DragValue::new(&mut s.tread).speed(1.0).range(150.0..=500.0).clamp_existing_to_range(false).suffix(" mm"));
            });
            ui.horizontal(|ui| {
                level_combo(ui, ("bldstairbot", k), &levels, &mut s.bottom);
                level_combo(ui, ("bldstairtop", k), &levels, &mut s.top);
            });
            ui.label(steps[k].as_str());
            if icons::button(ui, Icon::Delete, tr("Delete stair")).clicked() {
                remove = Some(k);
            }
            ui.end_row();
        }
    });
    if let Some(k) = remove {
        b.stairs.remove(k);
    }
}

fn roofs_section(ui: &mut egui::Ui, prj: &mut Project, st: &mut BuildingsUi, bi: usize) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(tr("Roofs")).strong());
        egui::ComboBox::from_id_salt("bldroofshape").selected_text(tr(st.roof_shape.title())).show_ui(ui, |ui| {
            for shape in RoofShape::ALL {
                ui.selectable_value(&mut st.roof_shape, shape, tr(shape.title()));
            }
        });
        if icons::text_button(ui, Icon::Plus, tr("New roof")).on_hover_text(tr("Over the rooms of the building with its eaves on top of the highest level")).clicked() {
            match roofs::add_roof(prj, bi, st.roof_shape) {
                Ok(_) => st.status.clear(),
                Err(e) => st.status = e,
            }
        }
    });
    if prj.layout.buildings[bi].roofs.is_empty() {
        ui.weak(tr("No roof yet: a roof lower than the ceilings of the rooms below it slopes their ceilings, also through several levels."));
        return;
    }
    // The rooms of the building under sloped ceilings, with their lowest and highest ceiling.
    let poses = panel::site_poses(prj);
    let sloped: Vec<String> = bld::building_rooms(&prj.layout, bi)
        .into_iter()
        .filter_map(|ri| {
            let e = &prj.layout.enclosures[ri];
            let c = roofs::ceiling_with(prj, &poses, ri)?;
            let (lo, hi) = c.range(&roofs::floor_polys(e));
            Some(tr_fmt!("{}: {} – {} m", e.name, format!("{:.2}", lo / 1000.0), format!("{:.2}", hi / 1000.0)))
        })
        .collect();
    let view = PvView::of(prj);
    let mut asked: Vec<(usize, RoofAsks)> = Vec::new();
    for (k, r) in prj.layout.buildings[bi].roofs.iter_mut().enumerate() {
        let asks = ui.group(|ui| roof_editor(ui, r, k, &view, false)).inner;
        *r = roofs::checked_roof(r.clone());
        asked.push((k, asks));
    }
    // Back to front, so that removing a roof leaves the indices of the others.
    for (k, asks) in asked.into_iter().rev() {
        apply_roof_asks(prj, bi, k, &asks, None);
    }
    if prj.layout.buildings.iter().flat_map(|b| &b.roofs).any(|r| !r.solar.is_empty()) {
        pv_design_row(ui, prj);
    }
    if !sloped.is_empty() {
        ui.label(RichText::new(tr("Rooms under sloped ceilings (lowest – highest ceiling)")).weak());
        for line in sloped {
            ui.label(line);
        }
    }
}

/// What was asked of a roof in its editor: to remove it, to add a roof window or a PV
/// array, to add a string to one of its arrays (its index).
#[derive(Default)]
struct RoofAsks {
    remove: bool,
    window: bool,
    pv: bool,
    string: Option<usize>,
}

/// Does what was asked of roof `k` of building `bi`; `at`: where a new roof window or PV
/// array goes (the building's floor plan), otherwise where they go by default. The id of
/// a new PV array.
fn apply_roof_asks(prj: &mut Project, bi: usize, k: usize, asks: &RoofAsks, at: Option<[f32; 2]>) -> Option<u64> {
    if asks.remove {
        prj.layout.buildings[bi].roofs.remove(k);
        return None;
    }
    if asks.window {
        let _ = roofs::add_window(prj, bi, k, at);
    }
    if let Some(index) = asks.string {
        let _ = strings::add_string(prj, solar::ArrayRef { roof: Some((bi, k)), index });
    }
    if asks.pv { solar::add_array(prj, bi, k, at).ok() } else { None }
}

/// A roof: its name, shape, the rectangle it covers, eaves, pitch, overhang and
/// thickness, its roof windows and its PV arrays with their strings. `at_click`: a new
/// window or array goes where the roof was clicked in the 3D view.
fn roof_editor(ui: &mut egui::Ui, r: &mut panel::Roof, k: usize, view: &PvView, at_click: bool) -> RoofAsks {
    let mut asks = RoofAsks::default();
    ui.horizontal_wrapped(|ui| {
        ui.add(egui::TextEdit::singleline(&mut r.name).desired_width(40.0));
        egui::ComboBox::from_id_salt(("bldroof", k)).selected_text(tr(r.shape.title())).show_ui(ui, |ui| {
            for shape in RoofShape::ALL {
                ui.selectable_value(&mut r.shape, shape, tr(shape.title()));
            }
        });
        if matches!(r.shape, RoofShape::Gable | RoofShape::Shed) {
            ui.checkbox(&mut r.along_z, tr("along z")).on_hover_text(tr("The ridge (or the slope of a shed roof) runs along z instead of x"));
        }
        if r.shape == RoofShape::Shed {
            ui.checkbox(&mut r.flip, tr("low side at the rear")).on_hover_text(tr("The low eaves at the rear or left instead of the front or right"));
        }
        ui.label(tr_fmt!("ridge {} m", format!("{:.2}", roofs::ridge_height(r) / 1000.0)));
        if icons::button(ui, Icon::Delete, tr("Delete roof")).clicked() {
            asks.remove = true;
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.label(tr("Covers"));
        ui.add(egui::DragValue::new(&mut r.x).speed(10.0).prefix("x ").suffix(" mm"));
        ui.add(egui::DragValue::new(&mut r.z).speed(10.0).prefix("z ").suffix(" mm"));
        ui.add(egui::DragValue::new(&mut r.width).speed(10.0).range(500.0..=200_000.0).clamp_existing_to_range(false).prefix("w "));
        ui.add(egui::DragValue::new(&mut r.depth).speed(10.0).range(500.0..=200_000.0).clamp_existing_to_range(false).prefix("d ").suffix(" mm"));
    })
    .response
    .on_hover_text(tr("Rear left corner and size of the rectangle it covers (the outer walls) in the building's floor plan"));
    ui.horizontal_wrapped(|ui| {
        ui.label(tr("Eaves"));
        ui.add(egui::DragValue::new(&mut r.eaves).speed(10.0).suffix(" mm")).on_hover_text(tr("Height of the underside of the roof over the walls above the ground level of the building; below the ceiling of a level it slopes the ceilings of the rooms there"));
        if r.shape != RoofShape::Flat {
            ui.label(tr("Pitch"));
            ui.add(egui::DragValue::new(&mut r.pitch).speed(0.5).range(1.0..=75.0).clamp_existing_to_range(false).suffix(" °"));
        }
        ui.label(tr("Overhang"));
        ui.add(egui::DragValue::new(&mut r.overhang).speed(10.0).range(0.0..=3000.0).clamp_existing_to_range(false).suffix(" mm"));
        ui.label(tr("Thickness"));
        ui.add(egui::DragValue::new(&mut r.thickness).speed(5.0).range(50.0..=1000.0).clamp_existing_to_range(false).suffix(" mm"));
    });
    let (window_hint, pv_hint) = if at_click {
        (tr("Where the roof was clicked in the 3D view"), tr("With its middle where the roof was clicked in the 3D view"))
    } else {
        (tr("Halfway up the front or right slope; move it to its place"), tr("In the middle of the front or right slope, on a flat roof tilted towards the front; move it to its place"))
    };
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(tr("Roof windows")).weak());
        if icons::text_button(ui, Icon::Plus, tr("Roof window")).on_hover_text(window_hint).clicked() {
            asks.window = true;
        }
    });
    let mut gone = None;
    for (w_k, w) in r.windows.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            ui.add_space(14.0);
            ui.add(egui::DragValue::new(&mut w.x).speed(10.0).prefix("x ").suffix(" mm"));
            ui.add(egui::DragValue::new(&mut w.z).speed(10.0).prefix("z ").suffix(" mm"));
            ui.add(egui::DragValue::new(&mut w.width).speed(5.0).range(200.0..=5000.0).clamp_existing_to_range(false).prefix("w "));
            ui.add(egui::DragValue::new(&mut w.length).speed(5.0).range(200.0..=5000.0).clamp_existing_to_range(false).prefix("l ").suffix(" mm"))
                .on_hover_text(tr("Width along the eaves and length up the slope"));
            if icons::button(ui, Icon::Delete, tr("Delete roof window")).clicked() {
                gone = Some(w_k);
            }
        });
    }
    if let Some(w_k) = gone {
        r.windows.remove(w_k);
    }
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(tr("PV arrays")).weak());
        if icons::text_button(ui, Icon::Plus, tr("PV array")).on_hover_text(pv_hint).clicked() {
            asks.pv = true;
        }
    });
    asks.string = pv_arrays(ui, &mut r.solar, false, view);
    asks
}

fn links_section(ui: &mut egui::Ui, prj: &mut Project, st: &mut BuildingsUi) {
    ui.label(RichText::new(tr("Links between buildings")).strong());
    let choices = entry_choices(prj);
    let poses = panel::site_poses(prj);
    let lengths: Vec<Option<f32>> = prj.layout.site_links.iter().map(|l| bld::site_link_length(prj, &poses, l)).collect();
    let mut remove = None;
    if !prj.layout.site_links.is_empty() {
        egui::Grid::new("bldlinks").num_columns(6).striped(true).spacing([8.0, 4.0]).show(ui, |ui| {
            for t in [tr("Name"), tr("Kind"), tr("From"), tr("To"), tr("Length"), ""] {
                ui.label(RichText::new(t).weak());
            }
            ui.end_row();
            for (k, l) in prj.layout.site_links.iter_mut().enumerate() {
                ui.add(egui::TextEdit::singleline(&mut l.name).desired_width(50.0));
                egui::ComboBox::from_id_salt(("bldlinkkind", k)).selected_text(l.kind.title()).show_ui(ui, |ui| {
                    for kind in LinkKind::ALL {
                        ui.selectable_value(&mut l.kind, kind, kind.title());
                    }
                });
                ui.label(entry_label(&choices, l.a));
                ui.label(entry_label(&choices, l.b));
                ui.horizontal(|ui| {
                    let mut given = l.length > 0.0;
                    if ui.checkbox(&mut given, tr("given")).on_hover_text(tr("Otherwise along its way from entry to entry")).changed() {
                        l.length = if given { lengths[k].unwrap_or(1000.0).round() } else { 0.0 };
                    }
                    if given {
                        ui.add(egui::DragValue::new(&mut l.length).speed(100.0).range(1.0..=10_000_000.0).clamp_existing_to_range(false).suffix(" mm"));
                    } else {
                        ui.label(lengths[k].map_or_else(|| tr("unknown").to_string(), |v| format!("{:.1} m", v / 1000.0)));
                    }
                });
                if icons::button(ui, Icon::Delete, tr("Delete link")).clicked() {
                    remove = Some(k);
                }
                ui.end_row();
            }
        });
    }
    if let Some(k) = remove {
        prj.layout.site_links.remove(k);
    }
    if choices.len() < 2 {
        ui.weak(tr("A link joins two building entries: add building entries to the outer walls of rooms in different buildings (Layout space › Building entry)."));
        return;
    }
    ui.horizontal_wrapped(|ui| {
        for (id_source, value) in [("from", &mut st.link.0), ("to", &mut st.link.1)] {
            egui::ComboBox::from_id_salt(("bldnewlink", id_source)).selected_text(entry_label(&choices, *value)).width(180.0).show_ui(ui, |ui| {
                for (id, label) in &choices {
                    ui.selectable_value(value, *id, label.as_str());
                }
            });
        }
        egui::ComboBox::from_id_salt("bldnewlinkkind").selected_text(st.kind.title()).show_ui(ui, |ui| {
            for kind in LinkKind::ALL {
                ui.selectable_value(&mut st.kind, kind, kind.title());
            }
        });
        if icons::text_button(ui, Icon::Plus, tr("Link")).on_hover_text(tr("Cables, tubes and pipes are routed through it from one building to the other")).clicked() {
            match bld::add_site_link(prj, st.link.0, st.link.1, st.kind, Vec::new(), None) {
                Ok(_) => st.status.clear(),
                Err(e) => st.status = e,
            }
        }
    });
}

/// The site plan: the rooms of all buildings seen from above (those of the level shown
/// highlighted), the shafts, the stairs reaching the level shown, the roofs with their
/// windows and the links between the buildings, the floor plan on paper under the level
/// shown and its installation. The tab of the floor plans on paper and of the
/// installation show their settings above it, for a level (the first one when all were
/// shown); gives the level a floor plan file is to be opened for.
fn site_plan_section(ui: &mut egui::Ui, prj: &mut Project, st: &mut BuildingsUi, an: &openecraft_core::analysis::Analysis, folder: Option<&std::path::Path>, ref_action: &mut Option<super::ref_drawings_ui::RefAction>) -> Option<u64> {
    let layout = &prj.layout;
    let b = layout.buildings.get(st.sel)?;
    let one_level = matches!(st.tab, Tab::FloorPlan | Tab::Installation);
    if one_level && !b.levels.iter().any(|l| l.id == st.level) {
        st.level = b.levels.first().map_or(0, |l| l.id);
    }
    let mut new_page = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new(tr("Site plan")).strong());
        let shown = b.levels.iter().find(|l| l.id == st.level).map_or_else(|| tr("All levels").to_string(), |l| l.name.clone());
        egui::ComboBox::from_id_salt("bldplanlevel").selected_text(shown).show_ui(ui, |ui| {
            if !one_level {
                ui.selectable_value(&mut st.level, 0, tr("All levels"));
            }
            for l in &b.levels {
                ui.selectable_value(&mut st.level, l.id, l.name.as_str());
            }
        });
        new_page = st.tab == Tab::Installation && st.level != 0 && ui.button(tr("New installation plan page")).on_hover_text(tr("A page with the installation plan of this level for printing and the PDF export")).clicked();
    });
    if new_page {
        let at = prj.pages.len();
        let i = openecraft_core::ops::add_page(prj, PageKind::InstallationPlan(st.level), at);
        st.status = tr_fmt!("Page {} added", prj.pages[i].name);
    }

    let mut open = None;
    match st.tab {
        Tab::FloorPlan if st.level != 0 => {
            if st.floor.section(ui, prj, st.level) {
                open = Some(st.level);
            }
            ui.separator();
            *ref_action = super::ref_drawings_ui::section(ui, prj, openecraft_core::ref_drawing::Owner::Level(st.level), folder);
            ui.separator();
        }
        Tab::Installation if st.level != 0 => {
            st.inst.section(ui, prj, an);
            ui.separator();
        }
        _ => {}
    }
    // Clicks are for the floor plan's points in its tab, for the installation in its.
    let installing = st.tab == Tab::Installation && st.level != 0 && st.inst.picking();
    if st.tab != Tab::FloorPlan {
        st.floor.stop_picking();
    }
    let (resp, size) = st.floor.site_plan(ui, prj, st.sel, st.level, installing);
    if st.level != 0 {
        if installing {
            st.inst.overlay(ui, prj, &resp, size, st.sel, st.level);
        } else {
            st.inst.paint(ui, prj, an, size, st.sel, st.level);
        }
    }
    st.floor.take_area(prj, st.level);
    open
}

/// Metres with one decimal.
fn metres(mm: f32) -> String {
    format!("{:.1} m", mm / 1000.0)
}

/// A row of the properties of a PV array: its name and its value.
fn row(ui: &mut egui::Ui, name: &str, value: impl Into<egui::WidgetText>) {
    ui.label(RichText::new(name).weak());
    ui.label(value);
    ui.end_row();
}

/// Everything about the PV array at `at`: where it is, its modules and power, its
/// mounting with its material, its earthing, its strings with their values and the
/// lengths of their leads, and its problems; whether a string is to be added.
#[allow(clippy::too_many_lines)]
fn pv_summary(ui: &mut egui::Ui, prj: &Project, at: solar::ArrayRef) -> bool {
    let (Some(on), Some(a)) = (solar::support(&prj.layout, at.roof), solar::array(&prj.layout, at)) else { return false };
    let place = solar::place_name(&prj.layout, on);
    let part = prj.parts.iter().chain(openecraft_core::parts::catalog()).find(|p| p.number == a.module);
    let poses = panel::site_poses(prj);
    let cabling = solar::cabling::cabling(prj, &poses, on, a);
    let geometry = on.geometry(a);
    let ground = a.mounting == PvMounting::Ground;
    let placed = |tag: &str| -> String {
        if tag.is_empty() {
            return tr("None").to_string();
        }
        match solar::cabling::placed_device(prj, &poses, tag) {
            Some((e, _)) => tr_fmt!("{} in {}", tag, prj.layout.enclosures[e].name),
            None if prj.devices.contains_key(tag) => tr_fmt!("{} (not placed in the layout)", tag),
            None => tr_fmt!("{} (no such device)", tag),
        }
    };
    ui.label(RichText::new(tr("Array")).strong());
    egui::Grid::new(("pvprops", a.id)).num_columns(2).striped(true).spacing([12.0, 4.0]).show(ui, |ui| {
        row(ui, tr("Name"), a.name.as_str());
        match on {
            solar::Support::Roof(b, r) => {
                row(ui, tr("Building"), if b.description.is_empty() { b.name.clone() } else { format!("{} – {}", b.name, b.description) });
                let roof = if r.name.is_empty() { tr(r.shape.title()).to_string() } else { format!("{} ({})", r.name, tr(r.shape.title())) };
                row(ui, tr("Roof"), roof);
            }
            solar::Support::Ground => row(ui, tr("Plot"), if prj.layout.plot.name.is_empty() { tr("Freestanding").to_string() } else { tr_fmt!("{}, freestanding", prj.layout.plot.name) }),
        }
        row(ui, tr("Middle"), format!("x {:.0} mm, z {:.0} mm", a.x, a.z));
        let n = solar::module_count(a);
        let orientation = if a.landscape { tr("landscape") } else { tr("portrait") };
        if ground {
            row(ui, tr("Modules"), tr_fmt!("{} rows of tables of {} × {} = {}, {}", a.rows, a.columns, a.stack, n, orientation));
        } else {
            row(ui, tr("Modules"), tr_fmt!("{} × {} = {}, {}", a.columns, a.rows, n, orientation));
        }
        if let Some(kw) = solar::peak_power(prj, a) {
            row(ui, tr("Peak power"), format!("{kw:.2} kWp"));
        }
        let area = n as f32 * a.module_width * a.module_length / 1e6;
        row(ui, tr("Module area"), format!("{area:.1} m²"));
        if let (Some(g), solar::Support::Roof(..)) = (&geometry, on) {
            let pitch = g.plane.slope().atan().to_degrees();
            row(ui, tr("Roof pitch"), format!("{pitch:.0}°"));
        }
    });
    ui.add_space(6.0);
    ui.label(RichText::new(tr("Module")).strong());
    egui::Grid::new(("pvpropsmodule", a.id)).num_columns(2).striped(true).spacing([12.0, 4.0]).show(ui, |ui| {
        row(ui, tr("Part number"), a.module.as_str());
        if let Some(p) = part {
            if !p.manufacturer.is_empty() {
                row(ui, tr("Manufacturer"), p.manufacturer.as_str());
            }
            row(ui, tr("Description"), p.description.as_str());
        }
        if let Some(w) = solar::module_power(prj, a) {
            row(ui, tr("Power"), format!("{w:.0} Wp"));
        }
        row(ui, tr("Size"), format!("{:.0} × {:.0} × {:.0} mm", a.module_width, a.module_length, a.module_height));
        if let Some(m) = solar::strings::module_data(prj, &a.module) {
            row(ui, tr("Open-circuit voltage"), format!("{:.1} V", m.voc));
            row(ui, tr("Short-circuit current"), format!("{:.2} A", m.isc));
            row(ui, tr("Voltage at maximum power"), format!("{:.1} V", m.vmp));
            row(ui, tr("Current at maximum power"), format!("{:.2} A", m.imp));
        }
    });
    ui.add_space(6.0);
    ui.label(RichText::new(tr("Mounting")).strong());
    egui::Grid::new(("pvpropsmount", a.id)).num_columns(2).striped(true).spacing([12.0, 4.0]).show(ui, |ui| {
        row(ui, tr("Mounting"), tr(a.mounting.title()));
        if a.mounting.is_tilted() {
            row(ui, tr("Tilt"), format!("{:.0}°", a.tilt));
            row(ui, tr("Facing"), format!("{:.0}°", a.azimuth));
            if ground {
                row(ui, tr("Lower edge"), format!("{:.0} mm", a.clearance));
                row(ui, tr("Post distance"), format!("{:.0} mm", a.span));
                if let Some(g) = &geometry {
                    row(ui, tr("Posts"), g.posts.len().to_string());
                }
            } else {
                row(ui, tr("Ballast"), format!("{:.0} kg", a.ballast));
            }
        } else {
            row(ui, tr("Hook distance"), format!("{:.0} mm", a.span));
        }
        row(ui, tr("Mounting system"), if a.system.is_empty() { tr("Generic").to_string() } else { a.system.clone() });
        if let Some(g) = &geometry {
            row(ui, tr("Earthing points"), g.earth.len().to_string());
        }
        row(ui, tr("Earthing busbar"), placed(&a.earthing));
        row(ui, tr("Generator junction box"), placed(&a.combiner));
        if let Some(l) = cabling.iter().find(|l| l.lead == solar::cabling::Lead::Earth) {
            row(ui, tr("Earthing conductor"), metres(vec3::path_length(&l.points)));
        }
        if !a.device.is_empty() {
            row(ui, tr("Device"), a.device.as_str());
        }
    });
    ui.add_space(4.0);
    egui::Grid::new(("pvpropsmaterial", a.id)).num_columns(3).striped(true).spacing([12.0, 3.0]).show(ui, |ui| {
        ui.label(RichText::new(tr("Part number")).weak());
        ui.label(RichText::new(tr("Description")).weak());
        ui.label(RichText::new(tr("Quantity")).weak());
        ui.end_row();
        for (number, qty) in solar::material(prj, a) {
            let desc = prj.parts.iter().chain(openecraft_core::parts::catalog()).find(|p| p.number == number).map_or("", |p| p.description.as_str());
            ui.label(number.as_str());
            ui.add(egui::Label::new(desc).truncate()).on_hover_text(desc);
            ui.label(if qty.fract() == 0.0 { format!("{qty:.0}") } else { format!("{qty:.2}") });
            ui.end_row();
        }
    });
    ui.add_space(6.0);
    let mut add_string = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new(tr("Strings")).strong());
        if icons::text_button(ui, Icon::Plus, tr("String")).on_hover_text(tr("The modules no string takes yet in series, on the first inverter")).clicked() {
            add_string = true;
        }
    });
    if a.strings.is_empty() {
        ui.weak(tr("No string yet: the modules are not connected."));
    } else {
        let m = solar::strings::module_data(prj, &a.module);
        egui::Grid::new(("pvpropsstrings", a.id)).num_columns(6).striped(true).spacing([12.0, 3.0]).show(ui, |ui| {
            for h in [tr("Name"), tr("Modules"), tr("Inverter"), tr("Voltage"), tr("Current"), tr("DC leads")] {
                ui.label(RichText::new(h).weak());
            }
            ui.end_row();
            for (si, s) in a.strings.iter().enumerate() {
                ui.label(s.name.as_str());
                ui.label(format!("{} × {}", s.series, s.parallel));
                ui.label(format!("{}  MPPT {}", placed(&s.inverter), s.mppt));
                match m {
                    Some(m) => {
                        let v = solar::strings::values(&m, &prj.layout.pv_design, s);
                        ui.label(format!("{:.0} / {:.0} / {:.0} V", v.voc_max, v.vmp_mean, v.vmp_min)).on_hover_text(tr("Highest voltage (open circuit at the lowest temperature), mean and lowest voltage (at maximum power at the mean and the highest temperature), current at maximum power, peak power"));
                        ui.label(format!("{:.1} A", v.imp));
                    }
                    None => {
                        ui.label("–");
                        ui.label("–");
                    }
                }
                let leads: f32 = cabling.iter().filter(|l| l.string == Some(si) && !l.to.is_empty() && matches!(l.lead, solar::cabling::Lead::Plus | solar::cabling::Lead::Minus)).map(|l| vec3::path_length(&l.points)).sum();
                ui.label(metres(leads)).on_hover_text(tr("Plus and minus leads from the modules to the inverter"));
                ui.end_row();
            }
        });
    }
    // Its problems: those of the arrays naming its place and it; of a freestanding one
    // also lying outside the plot boundary.
    let mut issues: Vec<String> = solar::problems(prj).into_iter().chain(solar::strings::problems(prj)).map(|i| i.message()).filter(|m| m.contains(place.as_str()) && m.contains(a.name.as_str())).collect();
    if at.roof.is_none() && plot::outside(prj).contains(&plot::Standing::PvArray(at.index)) {
        issues.push(tr_fmt!("The freestanding PV array {} stands outside the plot boundary", a.name));
    }
    if !issues.is_empty() {
        ui.add_space(6.0);
        for m in issues {
            ui.colored_label(crate::style::warning(), m);
        }
    }
    add_string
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

/// The parts of the project and the catalog of `subgroup` (whose technical value
/// `Mounting` is `mounting` where given): their numbers and descriptions.
fn parts_of(prj: &Project, subgroup: &str, mounting: Option<&str>) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for p in prj.parts.iter().chain(openecraft_core::parts::catalog()) {
        let fits = p.subgroup == subgroup && mounting.is_none_or(|m| p.tech_value("Mounting").is_some_and(|v| v.trim().eq_ignore_ascii_case(m)));
        if fits && !out.iter().any(|x| x.0 == p.number) {
            out.push((p.number.clone(), p.description.clone()));
        }
    }
    out
}

/// A choice of a part: empty for the one chosen automatically (`auto`, shown).
fn part_combo(ui: &mut egui::Ui, id_source: impl std::hash::Hash + std::fmt::Debug, value: &mut String, auto: &str, parts: &[(String, String)]) {
    let shown = if value.is_empty() { tr_fmt!("Automatic: {}", auto) } else { value.clone() };
    egui::ComboBox::from_id_salt(id_source).selected_text(shown).width(230.0).show_ui(ui, |ui| {
        ui.selectable_value(value, String::new(), tr_fmt!("Automatic: {}", auto));
        for (n, d) in parts {
            ui.selectable_value(value, n.clone(), n.as_str()).on_hover_text(d.as_str());
        }
    });
}

/// A choice of a material.
fn material_combo(ui: &mut egui::Ui, id_source: impl std::hash::Hash + std::fmt::Debug, value: &mut Option<panel::Material>, current: panel::Material) {
    egui::ComboBox::from_id_salt(id_source).selected_text(tr(current.title())).width(230.0).show_ui(ui, |ui| {
        for m in panel::Material::ALL {
            if ui.selectable_label(current == m, tr(m.title())).clicked() {
                *value = Some(m);
            }
        }
    });
}

/// The material list of `rows` (part, quantity, description).
fn material_rows(ui: &mut egui::Ui, id_source: impl std::hash::Hash + std::fmt::Debug, rows: &[(String, f32, String)]) {
    egui::Grid::new(id_source).num_columns(3).striped(true).spacing([12.0, 3.0]).show(ui, |ui| {
        ui.label(RichText::new(tr("Part number")).weak());
        ui.label(RichText::new(tr("Description")).weak());
        ui.label(RichText::new(tr("Quantity")).weak());
        ui.end_row();
        for (number, qty, desc) in rows {
            ui.label(number.as_str());
            ui.add(egui::Label::new(desc.as_str()).truncate()).on_hover_text(desc.as_str());
            ui.label(if qty.fract() == 0.0 { format!("{qty:.0}") } else { format!("{qty:.2}") });
            ui.end_row();
        }
    });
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
