//! Choosing how wire ends are terminated (bare, ferrule, ring terminal, …) in the
//! properties of a wire or a cable ([`openecraft_core::production::termination_of`]).

use super::routing_ui::{RouteRef, PICK};
use super::PanelUi;
use egui::RichText;
use openecraft_core::analysis::Analysis;
use openecraft_core::engine::CopyOnWrite;
use openecraft_core::model::Project;
use openecraft_core::geom::{dist_to_segment, P};
use openecraft_core::parts::opening_depth;
use openecraft_core::parts::vec3::V3;
use openecraft_core::potentials::WireProps;
use openecraft_core::production::{self, Termination};
use openecraft_i18n::{tr, tr_fmt};

/// The termination picked in a combo box (`None`: the default) showing `current`
/// (`None`: several different ones); twin ferrules only offered where `twin` (two wires
/// at the connection point).
fn choose(ui: &mut egui::Ui, id: impl egui::AsIdSalt, current: Option<Option<Termination>>, default: Termination, shown: String, twin: bool) -> Option<Option<Termination>> {
    let mut picked = None;
    egui::ComboBox::from_id_salt(id)
        .selected_text(shown)
        .width(150.0)
        .show_ui(ui, |ui| {
            if ui.selectable_label(current == Some(None), tr_fmt!("Default ({})", default.title())).clicked() {
                picked = Some(None);
            }
            for k in Termination::ALL.into_iter().filter(|k| twin || *k != Termination::TwinFerrule || current == Some(Some(*k))) {
                if ui.selectable_label(current == Some(Some(k)), k.title()).clicked() {
                    picked = Some(Some(k));
                }
            }
        })
        .response
        .on_hover_text(tr("How the wire is terminated at this end; by default as chosen for the connection point or its device, otherwise as its class, its potential or the project says, else as the layout sets ferrules"));
    picked
}

/// What a wire end gets: the stripping length, the part and the wire sharing its twin
/// ferrule.
fn gets(prj: &Project, ends: &production::Ends, at: &str, to: &str, cross_section: &str) -> String {
    let Some(e) = ends.end(prj, at, to, cross_section) else { return String::new() };
    let what = if e.part().is_empty() { e.describe() } else { format!("{} ({})", e.describe(), e.part()) };
    let what = match ends.twin(prj, at, to) {
        Some(t) => tr_fmt!("{}, together with the wire to {}", what, t.with),
        None => what,
    };
    tr_fmt!("strip {} mm, {}", format!("{:.0}", e.strip), what)
}

/// The ends of the cores of `cable`, each with its other end and cross-section, both
/// ways round. Cables are taken from the connections: the panel wiring only holds the
/// wires inside the enclosures.
pub(super) fn core_ends(prj: &Project, an: &Analysis, cable: &str) -> Vec<(String, String, String)> {
    an.connections
        .iter()
        .filter(|c| c.cable == cable)
        .flat_map(|c| {
            let (a, b) = (openecraft_core::netlist::pin_designation(prj, c.a), openecraft_core::netlist::pin_designation(prj, c.b));
            [(a.clone(), b.clone(), c.cross_section.clone()), (b, a, c.cross_section.clone())]
        })
        .collect()
}

/// An end of a wire or core: its connection point, its other end and its cross-section.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct EndOf {
    pub at: String,
    pub to: String,
    pub cross_section: String,
}

/// The lengths of the ferrule at `end` to choose from; the one picked and what it is
/// shortened to ([`production::set_sleeve`]).
fn sleeves(ui: &mut egui::Ui, prj: &Project, ends: &production::Ends, end: &EndOf) -> Option<(f32, f32)> {
    let e = ends.end(prj, &end.at, &end.to, &end.cross_section)?;
    let f = e.ferrule?;
    let twin = e.kind == Termination::TwinFerrule;
    let depth = opening_depth(ends.depth(&end.at));
    let chosen = prj.layout.terminations.iter().find(|t| t.at == end.at.as_str() && t.to == end.to.as_str()).map_or(0.0, |t| t.sleeve);
    let mut picked = None;
    if ui.selectable_label(chosen == 0.0, tr_fmt!("Fitting the terminal ({} mm)", f.fitting(twin, depth))).clicked() {
        picked = Some((0.0, 0.0));
    }
    for l in f.lengths(twin) {
        let text = if l > depth { tr_fmt!("{} mm, looks out {} mm", l, l - depth) } else { format!("{l} mm") };
        if ui.selectable_label(chosen == l && !f.cut(), text).clicked() {
            picked = Some((l, 0.0));
        }
    }
    if f.whole > depth && ui.selectable_label(f.cut(), tr_fmt!("{} mm, shortened to {} mm", f.whole, depth)).clicked() {
        picked = Some((f.whole, depth));
    }
    picked
}

/// The termination of all wires (or cores) at a connection point or device without a
/// choice of their own.
fn default_at(prj: &Project, at: &str) -> Termination {
    production::termination_of(prj, at, "").unwrap_or(if prj.layout.ferrules { Termination::Ferrule } else { Termination::Bare })
}

/// A change of the end `at` of the wire to `to`, picked in [`wire_ends`].
#[derive(Clone, Debug, PartialEq)]
pub struct EndChange {
    pub at: String,
    pub to: String,
    pub what: EndChoice,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EndChoice {
    /// The termination, none: the default ([`production::choose_termination`]).
    Termination(Option<Termination>),
    /// The length of the ferrule as sold and what it is shortened to, mm ([`production::set_sleeve`]).
    Ferrule(f32, f32),
    /// The stripping length, mm, 0: that of the termination ([`production::set_strip`]).
    Strip(f32),
}

impl EndChange {
    pub fn make(&self, prj: &mut Project, ends: &production::Ends) -> Result<(), String> {
        match self.what {
            EndChoice::Termination(kind) => production::choose_termination(prj, ends, &self.at, &self.to, kind),
            EndChoice::Ferrule(sleeve, cut) => {
                let cross_section = ends.wires_at(&self.at).iter().find(|(o, _)| *o == self.to).map_or(String::new(), |(_, cs)| cs.clone());
                production::set_sleeve(prj, ends, &self.at, &self.to, &cross_section, sleeve, cut)?;
            }
            EndChoice::Strip(strip) => production::set_strip(prj, ends, &self.at, &self.to, strip)?,
        }
        Ok(())
    }

    /// The command that makes the change, with its arguments.
    pub fn as_command(&self) -> (&'static str, serde_json::Value) {
        let (at, to) = (&self.at, &self.to);
        match self.what {
            EndChoice::Termination(kind) => ("set_termination", serde_json::json!({ "at": at, "to": to, "kind": kind.map_or("auto", |k| k.key()) })),
            EndChoice::Ferrule(sleeve, cut) => ("set_ferrule_length", serde_json::json!({ "at": at, "to": to, "length": sleeve, "shorten_to": cut })),
            EndChoice::Strip(strip) => ("set_stripping_length", serde_json::json!({ "at": at, "to": to, "length": strip })),
        }
    }
}

/// The two ends of a wire of `cross_section` from `from` to `to`, each with the choice of its termination, its ferrule and
/// its stripping length and with what it gets; a twin ferrule is chosen for both wires at the connection point.
pub fn wire_ends(ui: &mut egui::Ui, prj: &Project, ends: &production::Ends, from: &str, to: &str, cross_section: &str) -> Vec<EndChange> {
    let mut out = Vec::new();
    egui::Grid::new(("pwireends", from, to)).num_columns(2).spacing([10.0, 4.0]).show(ui, |ui| {
        for (at, other) in [(from, to), (to, from)] {
            let mut changed = |what| out.push(EndChange { at: at.into(), to: other.into(), what });
            ui.label(RichText::new(at).monospace());
            let own = prj.layout.terminations.iter().find(|t| t.at == at && t.to == other);
            let current = own.map(|t| t.kind);
            let default = ends.default_kind(prj, at, other);
            let shown = current.map_or_else(|| tr_fmt!("Default ({})", default.title()), |k| k.title().to_string());
            let twin = ends.wires_at(at).len() == 2;
            if let Some(kind) = choose(ui, ("wire_end", at, other), Some(current), default, shown, twin) {
                changed(EndChoice::Termination(kind));
            }
            ui.end_row();
            let given = ends.given(at, other);
            if current.is_none() && production::termination_of(prj, at, "").is_none() && !given.given.is_unset() {
                ui.label("");
                ui.label(RichText::new(WireProps::hint(default.title(), &given.source)).weak());
                ui.end_row();
            }
            ui.label("");
            ui.label(RichText::new(gets(prj, ends, at, other, cross_section)).weak());
            ui.end_row();
            let Some(now) = ends.end(prj, at, other, cross_section) else { continue };
            if let Some(f) = now.ferrule {
                ui.label("");
                let end = EndOf { at: at.into(), to: other.into(), cross_section: cross_section.into() };
                let mut picked = None;
                egui::ComboBox::from_id_salt(("ferrule_length", at, other)).selected_text(tr_fmt!("Ferrule {} mm", f.length)).width(150.0).show_ui(ui, |ui| picked = sleeves(ui, prj, ends, &end));
                if let Some((sleeve, cut)) = picked {
                    changed(EndChoice::Ferrule(sleeve, cut));
                }
                ui.end_row();
            }
            ui.label("");
            ui.horizontal(|ui| {
                let by_hand = own.is_some_and(|t| t.strip > 0.0);
                if let Some(strip) = strip_field(ui, (at, other), now.strip) {
                    changed(EndChoice::Strip(strip));
                }
                if by_hand && ui.small_button(tr("Reset")).on_hover_text(tr("The stripping length of the termination again")).clicked() {
                    changed(EndChoice::Strip(0.0));
                }
            });
            ui.end_row();
        }
    });
    out
}

/// The field of a stripping length: gives a new one when it is left.
fn strip_field(ui: &mut egui::Ui, id: (&str, &str), now: f32) -> Option<f32> {
    let key = egui::Id::unique(("strip_length", id));
    ui.label(tr("Stripping length"));
    let mut value = ui.data(|d| d.get_temp::<f32>(key)).unwrap_or(now);
    let r = ui.add(egui::DragValue::new(&mut value).speed(0.2).range(production::SHORTEST_STRIP..=production::LONGEST_STRIP).clamp_existing_to_range(false).max_decimals(0).suffix(" mm"));
    if r.has_focus() || r.dragged() {
        ui.data_mut(|d| d.insert_temp(key, value));
        return None;
    }
    ui.data_mut(|d| d.remove::<f32>(key));
    (value.round() != now.round()).then_some(value.round())
}

impl PanelUi {
    /// The menu entries of a ferrule right-clicked in the 3D view: another length, shorten
    /// it to the depth of its terminal.
    pub(super) fn ferrule_menu(&mut self, ui: &mut egui::Ui, prj: &mut CopyOnWrite<'_>, an: &Analysis) {
        let Some(end) = &self.ferrule_clicked.clone() else { return };
        let Some(e) = an.ends.end(prj, &end.at, &end.to, &end.cross_section) else { return };
        let Some(f) = e.ferrule else { return };
        ui.label(RichText::new(format!("{}: {}", end.at, e.describe())).weak());
        let mut picked = None;
        ui.menu_button(tr("Ferrule length"), |ui| picked = sleeves(ui, prj, &an.ends, end));
        let depth = opening_depth(an.ends.depth(&end.at));
        if e.looks_out(depth) > 0.0 && ui.button(tr_fmt!("Shorten ferrule to {} mm", depth)).on_hover_text(tr("The metal sleeve is longer than the opening of the connection point is deep (8 mm where the part does not tell it): cuts it to that depth, and the wire is stripped as long")).clicked() {
            picked = Some((f.whole, depth));
        }
        if f.cut() && ui.button(tr("Ferrule in full length")).clicked() {
            picked = Some((f.whole, 0.0));
        }
        if let Some((sleeve, cut)) = picked {
            if let Err(error) = production::set_sleeve(prj.write(), &an.ends, &end.at, &end.to, &end.cross_section, sleeve, cut) {
                self.status = error;
            }
            ui.close();
        }
        ui.separator();
    }

    /// The end of the wire or cable selected whose ferrule (of `ferrules`, seen through
    /// `on_screen`) lies under the pointer at `ptr`.
    pub(super) fn ferrule_near(&self, an: &Analysis, ferrules: &[(EndOf, [V3; 2], RouteRef)], on_screen: impl Fn(V3) -> Option<P>, ptr: P) -> Option<EndOf> {
        let (wire, route) = (self.wire_index(an), self.selected_route.as_deref());
        let mine = |t: &RouteRef| match t {
            RouteRef::Wire(wi) => wire == Some(*wi),
            RouteRef::Item(key) => route == Some(key.as_str()),
            RouteRef::Segment(_) | RouteRef::None => false,
        };
        let seen = ferrules.iter().filter(|(_, _, t)| mine(t)).filter_map(|(end, [a, b], _)| Some((dist_to_segment(ptr, on_screen(*a)?, on_screen(*b)?), end)));
        seen.filter(|(d, _)| *d <= PICK).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, end)| end.clone())
    }

    /// The two ends of a wire of `cross_section` from `from` to `to` ([`wire_ends`]), their changes made.
    pub(super) fn wire_ends(&mut self, ui: &mut egui::Ui, prj: &mut Project, an: &Analysis, from: &str, to: &str, cross_section: &str) {
        ui.label(RichText::new(tr("Wire ends")).strong());
        for change in wire_ends(ui, prj, &an.ends, from, to, cross_section) {
            if let Err(error) = change.make(prj, &an.ends) {
                self.status = error;
            }
        }
    }

    /// The ends of a cable at its devices: one choice sets the termination of all its
    /// cores there.
    pub(super) fn cable_ends(&mut self, ui: &mut egui::Ui, prj: &mut Project, an: &Analysis, cable: &str, devices: [&str; 2]) {
        // Each core's end at a device and its other end.
        let cores = core_ends(prj, an, cable);
        if cores.is_empty() {
            return;
        }
        ui.label(RichText::new(tr("Cable ends")).strong());
        egui::Grid::new("rcableends").num_columns(2).spacing([10.0, 4.0]).show(ui, |ui| {
            for device in devices {
                let at: Vec<&(String, String, String)> = cores.iter().filter(|(end, _, _)| end.split_once(':').is_some_and(|(d, _)| d == device)).collect();
                if at.is_empty() {
                    continue;
                }
                ui.label(RichText::new(device).monospace());
                let chosen: Vec<Option<Termination>> = at.iter().map(|(end, other, _)| prj.layout.terminations.iter().find(|t| &t.at == end && &t.to == other).map(|t| t.kind)).collect();
                let current = chosen.iter().all(|c| *c == chosen[0]).then_some(chosen[0]);
                let default = default_at(prj, device);
                let shown = match current {
                    Some(Some(k)) => k.title().to_string(),
                    Some(None) => tr_fmt!("Default ({})", default.title()),
                    None => tr("Mixed").to_string(),
                };
                if let Some(kind) = choose(ui, ("cable_end", cable, device), current, default, shown, false) {
                    for (end, other, _) in &at {
                        production::set_termination(prj, end, other, kind);
                    }
                }
                ui.end_row();
            }
        });
    }
}
