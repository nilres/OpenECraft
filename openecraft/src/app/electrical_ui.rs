//! Electrical calculations: supply and installation conditions, short circuit and
//! selectivity, loads and power supply budgets, safety functions (ISO 13849-1) and
//! the rule libraries / customer rule sets the project is verified against.

use openecraft_ui::icons::{self, Icon};
use openecraft_i18n::{tr, tr_fmt};
use super::App;
use openecraft_core::electrical::{Coordination, Earthing, Electrical, Insulation, Material, Transformer};
use openecraft_core::engine::{FieldValue, Op as EngineOp, Origin, TypedOp};
use openecraft_core::shortcircuit::Source;
use crate::io::Purpose;
use openecraft_core::model::{ReportId, ReportKind};
use openecraft_core::table::Table;
use openecraft_core::rules::{self, Check, Condition, Level, LimitOverrides, Op, RuleSet, Scope};
use openecraft_core::safety::{self, Category, Pl, SafetyFunction, Subsystem};
use egui::{Color32, RichText};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Supply,
    ShortCircuit,
    Loads,
    Safety,
    Rules,
}

#[derive(Default)]
pub struct ElectricalUi {
    pub open: bool,
    tab: Tab,
    /// Customer rule set being edited.
    rule_set: Option<usize>,
}

/// A report table with a jump button per row that has a target.
fn table_grid(ui: &mut egui::Ui, id: &str, t: &Table, jump: &mut Option<(usize, u64)>) {
    if t.rows.is_empty() {
        ui.weak(tr("Nothing to show."));
        return;
    }
    egui::ScrollArea::both().id_salt(id).max_height(260.0).auto_shrink([false, true]).show(ui, |ui| {
        egui::Grid::new(id).striped(true).spacing([10.0, 3.0]).show(ui, |ui| {
            ui.label("");
            for h in t.header_texts() {
                ui.label(RichText::new(h).strong());
            }
            ui.end_row();
            for (row, target) in t.rows.iter().zip(&t.targets) {
                match target {
                    Some(tg) => {
                        if icons::button(ui, Icon::Next, tr("Click to show")).clicked() {
                            *jump = Some(*tg);
                        }
                    }
                    None => {
                        ui.label("");
                    }
                }
                for c in row {
                    ui.label(c);
                }
                ui.end_row();
            }
        });
    });
}

fn combo<T: PartialEq + Copy>(ui: &mut egui::Ui, id: impl std::hash::Hash + std::fmt::Debug, value: &mut T, all: &[T], title: impl Fn(T) -> String) {
    egui::ComboBox::from_id_salt(id).selected_text(title(*value)).show_ui(ui, |ui| {
        for x in all {
            ui.selectable_value(value, *x, title(*x));
        }
    });
}

/// An optional limit: checkbox and value.
fn limit_num(ui: &mut egui::Ui, label: &str, v: &mut Option<f32>, default: f32, suffix: &str, speed: f64) {
    let mut on = v.is_some();
    ui.checkbox(&mut on, label);
    match (on, v.as_mut()) {
        (true, Some(x)) => {
            ui.add(egui::DragValue::new(x).speed(speed).range(0.0..=100000.0).clamp_existing_to_range(false).suffix(suffix));
        }
        (true, None) => *v = Some(default),
        (false, _) => {
            *v = None;
            ui.label("");
        }
    }
    ui.end_row();
}

fn limit_flag(ui: &mut egui::Ui, label: &str, v: &mut Option<bool>) {
    let mut on = v.unwrap_or(false);
    // Written on a click only: a `Some(false)` of an imported rule set stays as it is while shown.
    if ui.checkbox(&mut on, label).changed() {
        *v = on.then_some(true);
    }
    ui.label("");
    ui.end_row();
}

/// A single-line field over `value`, the text as the project holds it: `norm` of what was typed
/// (tags joined by blanks). While the field has the focus it shows the text as typed, kept in
/// egui's temporary memory, so that a blank typed between two words survives the splitting of
/// each frame; a typed text that no longer means `value` (undo, a change from elsewhere) gives way
/// to it. Gives the text as typed when it changed in this frame.
fn typed_text(ui: &mut egui::Ui, salt: impl std::hash::Hash + std::fmt::Debug, value: &str, norm: impl Fn(&str) -> String, hint: &str, width: f32) -> (egui::Response, Option<String>) {
    let id = ui.make_persistent_id(salt);
    let typed = id.with("typed");
    let mut text = shown_text(ui.data(|d| d.get_temp::<String>(typed)), value, norm);
    let r = ui.add(egui::TextEdit::singleline(&mut text).id(id).hint_text(hint).desired_width(width));
    let changed = r.changed().then(|| text.clone());
    if r.has_focus() {
        ui.data_mut(|d| d.insert_temp(typed, text));
    } else {
        ui.data_mut(|d| d.remove::<String>(typed));
    }
    (r, changed)
}

/// The text a field over `value` shows: the text `typed` while `norm` of it is still `value`.
fn shown_text(typed: Option<String>, value: &str, norm: impl Fn(&str) -> String) -> String {
    typed.filter(|t| norm(t) == value).unwrap_or_else(|| value.to_string())
}

/// The device tags of a text, separated by blanks.
fn parse_tags(text: &str) -> Vec<String> {
    text.split_whitespace().map(String::from).collect()
}

fn condition_edit(ui: &mut egui::Ui, id: impl std::hash::Hash + std::fmt::Debug + Copy, c: &mut Condition, scope: Scope) {
    egui::ComboBox::from_id_salt((id, "field")).selected_text(&c.field).width(110.0).show_ui(ui, |ui| {
        for f in scope.fields() {
            ui.selectable_value(&mut c.field, f.to_string(), *f);
        }
    });
    ui.add(egui::TextEdit::singleline(&mut c.field).desired_width(90.0)).on_hover_text(tr("Field; tech:<name> for tech data of parts, prop:<name> for project properties"));
    combo(ui, (id, "op"), &mut c.op, &Op::ALL, |o| o.title().into());
    if c.op.needs_value() {
        ui.add(egui::TextEdit::singleline(&mut c.value).desired_width(110.0));
    }
}

fn result_color(ok: bool) -> Color32 {
    if ok {
        Color32::from_rgb(50, 170, 80)
    } else {
        crate::style::error()
    }
}

/// What the user did in the pane beside editing values, done after drawing as one undo step each.
/// Items are named by their index.
#[derive(Clone, Debug, PartialEq)]
enum Action {
    AddCoordination,
    RemoveCoordination(usize),
    AddSafety,
    RemoveSafety(usize),
    /// Adds a subsystem to the safety function.
    AddSubsystem(usize),
    /// Removes the subsystem (safety function, subsystem).
    RemoveSubsystem(usize, usize),
    /// Verifies against the rule library (id) or no longer.
    Library(String, bool),
    AddRuleSet,
    RemoveRuleSet(usize),
    /// Adds a check to the rule set.
    AddCheck(usize),
    /// Removes the check (rule set, check).
    RemoveCheck(usize, usize),
    /// Adds a condition to the check (rule set, check).
    AddCondition(usize, usize),
    /// Removes the condition (rule set, check, condition).
    RemoveCondition(usize, usize, usize),
}

/// The op that sets the electrical data of the project, now `before`, to `after`.
fn electrical_op(before: Electrical, after: Electrical) -> EngineOp {
    EngineOp::Typed(TypedOp::SetField { before: Arc::new(FieldValue::electrical(before)), after: Arc::new(FieldValue::electrical(after)) })
}

/// Customer rule sets `sets` in `el`: they replace those of the same name.
fn merge_rule_sets(el: &mut Electrical, sets: Vec<RuleSet>) {
    for s in sets {
        match el.rule_sets.iter_mut().find(|r| r.name == s.name) {
            Some(r) => *r = s,
            None => el.rule_sets.push(s),
        }
    }
}

impl App {
    pub(super) fn electrical_pane(&mut self, ui: &mut egui::Ui) {
        let ctx = &ui.ctx().clone();
        let (mut jump, mut report) = (None, None);
        let mut actions = Vec::new();
        let mut el = self.session.prj.electrical.clone();
        ui.scope(|ui| {
            ui.horizontal(|ui| {
                let tab = &mut self.electrical_ui.tab;
                ui.selectable_value(tab, Tab::Supply, tr("Supply and conditions"));
                ui.selectable_value(tab, Tab::ShortCircuit, tr("Short circuit and selectivity"));
                ui.selectable_value(tab, Tab::Loads, tr("Loads"));
                ui.selectable_value(tab, Tab::Safety, tr("Functional safety"));
                ui.selectable_value(tab, Tab::Rules, tr("Rule sets and verification"));
            });
            ui.separator();
            egui::ScrollArea::vertical().id_salt("electrical_tab").auto_shrink([false, false]).show(ui, |ui| match self.electrical_ui.tab {
                Tab::Supply => self.supply_tab(ui, &mut el),
                Tab::ShortCircuit => self.short_circuit_tab(ui, &mut el, &mut jump, &mut report, &mut actions),
                Tab::Loads => self.loads_tab(ui, &mut jump, &mut report),
                Tab::Safety => self.safety_tab(ui, &mut el, &mut report, &mut actions),
                Tab::Rules => self.rules_tab(ctx, ui, &mut el, &mut jump, &mut report, &mut actions),
            });
        });
        self.open_electrical(el);
        for a in actions {
            self.electrical_action(a);
        }
        if let Some(k) = report {
            self.report_kind = k;
            self.show_reports = true;
        }
        if let Some((page, id)) = jump {
            self.goto(page, id);
        }
    }

    /// The electrical data `after` instead of the project's, as an edit that stays open while the
    /// user types or drags: one undo step at the commit after the gesture.
    fn open_electrical(&mut self, after: Electrical) {
        if after != self.session.prj.electrical {
            // Made from the project's own field: the op fits.
            _ = self.session.apply_ops(vec![electrical_op(self.session.prj.electrical.clone(), after)]);
        }
    }

    /// Changes the electrical data by `f` as one undo step named `command`, with no command of the
    /// plugin: the pane keeps working with the plugin switched off. An edit still open is committed first.
    fn electrical_step(&mut self, command: &str, f: impl FnOnce(&mut Electrical)) {
        if self.session.has_open_ops() {
            self.session.commit(true);
        }
        let before = self.session.prj.electrical.clone();
        let mut after = before.clone();
        f(&mut after);
        if after != before {
            // Made from the project's own field: the op fits.
            _ = self.session.edit_ops(Origin::Editor, command, vec![electrical_op(before, after)]);
        }
    }

    fn electrical_action(&mut self, a: Action) {
        match a {
            Action::AddCoordination => self.electrical_step("coordination_table", |el| el.coordination.push(Coordination::default())),
            Action::RemoveCoordination(i) => self.electrical_step("coordination_table", |el| {
                if i < el.coordination.len() {
                    el.coordination.remove(i);
                }
            }),
            Action::AddSafety => self.electrical_step("safety_functions", |el| {
                let n = el.safety.len() + 1;
                let sub = |name: &str| Subsystem { name: name.into(), category: Category::Three, dc: 90.0, operations: 10000.0, ccf: true, ..Default::default() };
                el.safety.push(SafetyFunction {
                    name: format!("SF{n}"),
                    required: Pl::D,
                    subsystems: vec![sub(tr("Input")), sub(tr("Logic")), sub(tr("Output"))],
                    ..Default::default()
                });
            }),
            Action::RemoveSafety(i) => self.electrical_step("safety_functions", |el| {
                if i < el.safety.len() {
                    el.safety.remove(i);
                }
            }),
            Action::AddSubsystem(fi) => self.electrical_step("safety_functions", |el| {
                if let Some(f) = el.safety.get_mut(fi) {
                    f.subsystems.push(Subsystem { name: tr_fmt!("Subsystem {}", f.subsystems.len() + 1), category: Category::Three, dc: 90.0, ccf: true, ..Default::default() });
                }
            }),
            Action::RemoveSubsystem(fi, si) => self.electrical_step("safety_functions", |el| {
                if let Some(f) = el.safety.get_mut(fi).filter(|f| si < f.subsystems.len()) {
                    f.subsystems.remove(si);
                }
            }),
            Action::Library(id, on) => self.electrical_step("rule_sets", |el| {
                el.standards.retain(|s| *s != id);
                if on {
                    el.standards.push(id);
                }
            }),
            Action::AddRuleSet => {
                self.electrical_step("rule_sets", |el| {
                    let n = el.rule_sets.len() + 1;
                    el.rule_sets.push(RuleSet { name: tr_fmt!("Rule set {}", n), active: true, ..Default::default() });
                });
                self.electrical_ui.rule_set = self.session.prj.electrical.rule_sets.len().checked_sub(1);
            }
            Action::RemoveRuleSet(i) => {
                self.electrical_step("rule_sets", |el| {
                    if i < el.rule_sets.len() {
                        el.rule_sets.remove(i);
                    }
                });
                self.electrical_ui.rule_set = None;
            }
            Action::AddCheck(ri) => self.electrical_step("rule_sets", |el| {
                if let Some(r) = el.rule_sets.get_mut(ri) {
                    r.checks.push(Check { require: Condition { field: "description".into(), ..Default::default() }, ..Default::default() });
                }
            }),
            Action::RemoveCheck(ri, ci) => self.electrical_step("rule_sets", |el| {
                if let Some(r) = el.rule_sets.get_mut(ri).filter(|r| ci < r.checks.len()) {
                    r.checks.remove(ci);
                }
            }),
            Action::AddCondition(ri, ci) => self.electrical_step("rule_sets", |el| {
                if let Some(c) = el.rule_sets.get_mut(ri).and_then(|r| r.checks.get_mut(ci)) {
                    c.when.push(Condition { field: c.scope.fields()[0].into(), ..Default::default() });
                }
            }),
            Action::RemoveCondition(ri, ci, wi) => self.electrical_step("rule_sets", |el| {
                if let Some(c) = el.rule_sets.get_mut(ri).and_then(|r| r.checks.get_mut(ci)).filter(|c| wi < c.when.len()) {
                    c.when.remove(wi);
                }
            }),
        }
    }

    fn supply_tab(&mut self, ui: &mut egui::Ui, el: &mut Electrical) {
        ui.label(RichText::new(tr("Supply")).strong());
        egui::Grid::new("el_supply").num_columns(2).show(ui, |ui| {
            let s = &mut el.supply;
            ui.label(tr("Voltage (line to line)"));
            ui.add(egui::DragValue::new(&mut s.voltage).speed(1.0).range(1.0..=1000.0).clamp_existing_to_range(false).suffix(" V"));
            ui.end_row();
            ui.label(tr("Frequency"));
            ui.add(egui::DragValue::new(&mut s.frequency).speed(1.0).range(0.0..=400.0).clamp_existing_to_range(false).suffix(" Hz"));
            ui.end_row();
            ui.label(tr("Earthing system"));
            combo(ui, "el_earthing", &mut s.earthing, &Earthing::ALL, |e| e.title().into());
            ui.end_row();
            if s.earthing == Earthing::It {
                ui.label("");
                ui.checkbox(&mut s.neutral, tr("Distributed neutral")).on_hover_text(tr("The second fault is checked at the line-to-earth voltage"));
                ui.end_row();
            }
            let mut fed = s.transformer.is_some();
            ui.label(tr("Source"));
            ui.horizontal(|ui| {
                ui.radio_value(&mut fed, false, tr("Short-circuit currents"));
                ui.radio_value(&mut fed, true, tr("Transformer"));
            });
            ui.end_row();
            if fed != s.transformer.is_some() {
                s.transformer = fed.then(Transformer::default);
            }
            match &mut s.transformer {
                Some(t) => {
                    ui.label(tr("Rated power"));
                    ui.add(egui::DragValue::new(&mut t.power).speed(10.0).range(1.0..=10000.0).clamp_existing_to_range(false).suffix(" kVA"));
                    ui.end_row();
                    ui.label(tr("Short-circuit voltage"));
                    ui.add(egui::DragValue::new(&mut t.uk).speed(0.1).range(0.5..=20.0).clamp_existing_to_range(false).suffix(" %"));
                    ui.end_row();
                    ui.label(tr("Load losses"));
                    ui.add(egui::DragValue::new(&mut t.losses).speed(10.0).range(0.0..=200000.0).clamp_existing_to_range(false).suffix(" W")).on_hover_text(tr("0 = typical value of the rated power"));
                    ui.end_row();
                    ui.label(tr("Short-circuit power of the network"));
                    ui.add(egui::DragValue::new(&mut t.network).speed(10.0).range(0.0..=100000.0).clamp_existing_to_range(false).suffix(" MVA")).on_hover_text(tr("0 = infinite"));
                    ui.end_row();
                }
                None => {
                    ui.label(tr("Highest short-circuit current"));
                    ui.add(egui::DragValue::new(&mut s.ik_max).speed(0.1).range(0.1..=200.0).clamp_existing_to_range(false).suffix(" kA")).on_hover_text(tr("Three-phase short-circuit current at the supply point"));
                    ui.end_row();
                    ui.label(tr("Lowest fault current"));
                    ui.add(egui::DragValue::new(&mut s.ik_min).speed(0.01).range(0.0..=200.0).clamp_existing_to_range(false).suffix(" kA")).on_hover_text(tr("Line to PE at the supply point; 0 = from the highest short-circuit current"));
                    ui.end_row();
                    ui.label(tr("R/X of the supply"));
                    ui.add(egui::DragValue::new(&mut s.rx).speed(0.01).range(0.0..=10.0).clamp_existing_to_range(false));
                    ui.end_row();
                }
            }
            ui.label("");
            ui.checkbox(&mut s.motors, tr("Motors feed the short circuit")).on_hover_text(tr("Asynchronous motors on the mains add to the highest short-circuit current (IEC 60909-0)"));
            ui.end_row();
            ui.label(tr("Rated current of the supply"));
            ui.add(egui::DragValue::new(&mut s.rated_current).speed(1.0).range(0.0..=10000.0).clamp_existing_to_range(false).suffix(" A")).on_hover_text(tr("0 = not limited"));
            ui.end_row();
        });
        let src = Source::of(&el.supply);
        ui.weak(tr_fmt!("At the supply point: Ik3 max {} kA, Ik1 min {} kA", format!("{:.2}", src.ik3 / 1000.0), format!("{:.2}", src.ik1 / 1000.0)));
        ui.separator();
        ui.label(RichText::new(tr("Installation conditions of the conductors")).strong());
        egui::Grid::new("el_conditions").num_columns(2).show(ui, |ui| {
            let c = &mut el.conditions;
            ui.label(tr("Ambient temperature"));
            ui.add(egui::DragValue::new(&mut c.ambient).speed(1.0).range(-40.0..=85.0).clamp_existing_to_range(false).suffix(" °C"));
            ui.end_row();
            ui.label(tr("Loaded circuits bunched together"));
            ui.add(egui::DragValue::new(&mut c.grouped).speed(0.1).range(1..=50).clamp_existing_to_range(false));
            ui.end_row();
            ui.label(tr("Conductor material"));
            combo(ui, "el_material", &mut c.material, &Material::ALL, |m| m.title().into());
            ui.end_row();
            ui.label(tr("Insulation"));
            combo(ui, "el_insulation", &mut c.insulation, &Insulation::ALL, |m| m.title().into());
            ui.end_row();
            ui.label(tr("Diversity factor"));
            ui.add(egui::DragValue::new(&mut el.diversity).speed(0.01).range(0.0..=1.0).clamp_existing_to_range(false)).on_hover_text(tr("0 = rated diversity factor of IEC 61439-1, table 101"));
            ui.end_row();
        });
        ui.weak(tr_fmt!("Current-carrying capacity: {} × IEC 60204-1, table 6", format!("{:.2}", el.conditions.factor())));
        ui.separator();
        let l = rules::limits(&self.session.prj);
        ui.label(RichText::new(tr("Limits in effect")).strong());
        let yes = |b: bool| if b { tr("yes") } else { tr("no") };
        egui::Grid::new("el_limits").num_columns(2).striped(true).show(ui, |ui| {
            for (label, value) in [
                (tr("Voltage drop"), format!("{} %", l.voltage_drop)),
                (tr("Disconnection of final circuits"), format!("{} s", l.disconnect_final)),
                (tr("Disconnection of distribution circuits"), format!("{} s", l.disconnect_distribution)),
                (tr("Smallest cross-section of power circuits"), format!("{} mm²", l.min_cross_section_power)),
                (tr("Smallest cross-section of control circuits"), format!("{} mm²", l.min_cross_section_control)),
                (tr("Load reserve"), format!("{} %", l.load_reserve)),
                (tr("Highest phase unbalance"), if l.max_unbalance > 0.0 { format!("{} %", l.max_unbalance) } else { "–".into() }),
                (tr("Total selectivity"), yes(l.total_selectivity).into()),
                (tr("Shielded drive cables"), yes(l.shield_drive_cables).into()),
                (tr("Shielded analogue cables"), yes(l.shield_analog_cables).into()),
                (tr("Surge protection"), yes(l.surge_protection).into()),
            ] {
                ui.label(label);
                ui.label(value);
                ui.end_row();
            }
        });
    }

    fn short_circuit_tab(&mut self, ui: &mut egui::Ui, el: &mut Electrical, jump: &mut Option<(usize, u64)>, report: &mut Option<ReportId>, actions: &mut Vec<Action>) {
        ui.weak(tr("Breaking capacity against the short-circuit current at each protective device of the mains, disconnection at the lowest fault current at the end of its circuit, short-circuit withstand of the cables and selectivity with the device upstream."));
        for (k, id) in [(ReportKind::ShortCircuit, "el_sc"), (ReportKind::Selectivity, "el_sel")] {
            ui.horizontal(|ui| {
                ui.label(RichText::new(k.title()).strong());
                if icons::text_button(ui, Icon::Report, tr("Report")).clicked() {
                    *report = Some(k.into());
                }
            });
            if let Some(t) = self.session.report(k) {
                table_grid(ui, id, &t, jump);
            }
            ui.add_space(6.0);
        }
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr("Manufacturer's coordination tables")).strong());
            if icons::text_button(ui, Icon::Plus, tr("Entry")).clicked() {
                actions.push(Action::AddCoordination);
            }
        });
        ui.weak(tr("Selectivity and back-up protection of device pairs as tested by the manufacturer, by part number. They replace the estimate from the time-current curves."));
        let table = &mut el.coordination;
        if table.is_empty() {
            return;
        }
        egui::Grid::new("el_coordination").striped(true).spacing([8.0, 3.0]).show(ui, |ui| {
            for h in [tr("Upstream part"), tr("Downstream part"), tr("Selective up to (kA)"), tr("Back-up up to (kA)"), ""] {
                ui.label(RichText::new(h).strong());
            }
            ui.end_row();
            for (i, c) in table.iter_mut().enumerate() {
                ui.add(egui::TextEdit::singleline(&mut c.upstream).desired_width(150.0));
                ui.add(egui::TextEdit::singleline(&mut c.downstream).desired_width(150.0));
                ui.add(egui::DragValue::new(&mut c.selectivity).speed(0.1).range(0.0..=200.0).clamp_existing_to_range(false)).on_hover_text(tr("0 = not given"));
                ui.add(egui::DragValue::new(&mut c.backup).speed(0.1).range(0.0..=200.0).clamp_existing_to_range(false)).on_hover_text(tr("0 = not given"));
                if icons::button(ui, Icon::Delete, tr("Delete")).clicked() {
                    actions.push(Action::RemoveCoordination(i));
                }
                ui.end_row();
            }
        });
    }

    fn loads_tab(&mut self, ui: &mut egui::Ui, jump: &mut Option<(usize, u64)>, report: &mut Option<ReportId>) {
        ui.weak(tr("Power and current of the loads of the mains (motors, drives, heaters, power supplies, transformers), the load of each protective device, the demand with the diversity factor and the load budget of the power supplies."));
        for (k, id) in [(ReportKind::LoadCalculation, "el_loads"), (ReportKind::PowerSupplyBudget, "el_psu")] {
            ui.horizontal(|ui| {
                ui.label(RichText::new(k.title()).strong());
                if icons::text_button(ui, Icon::Report, tr("Report")).clicked() {
                    *report = Some(k.into());
                }
            });
            if let Some(t) = self.session.report(k) {
                table_grid(ui, id, &t, jump);
            }
            ui.add_space(6.0);
        }
    }

    fn safety_tab(&mut self, ui: &mut egui::Ui, el: &mut Electrical, report: &mut Option<ReportId>, actions: &mut Vec<Action>) {
        ui.weak(tr("Safety functions of ISO 13849-1: each subsystem (input, logic, output) with the devices of a channel, its category, diagnostic coverage and operations per year. Devices count with PL / PFHd, MTTFd or B10d of their parts."));
        ui.horizontal(|ui| {
            if icons::text_button(ui, Icon::Plus, tr("Safety function")).clicked() {
                actions.push(Action::AddSafety);
            }
            if icons::text_button(ui, Icon::Report, tr("Report")).clicked() {
                *report = Some(ReportKind::SafetyFunctions.into());
            }
        });
        let evaluations: Vec<safety::Evaluation> = self.session.prj.electrical.safety.iter().map(|f| safety::evaluate(&self.session.prj, f)).collect();
        for (fi, (f, e)) in el.safety.iter_mut().zip(&evaluations).enumerate() {
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                ui.add(egui::TextEdit::singleline(&mut f.name).desired_width(160.0));
                ui.add(egui::TextEdit::singleline(&mut f.description).hint_text(tr("Description")).desired_width(240.0));
                ui.label(tr("Required"));
                combo(ui, ("sf_req", fi), &mut f.required, &Pl::ALL, |p| safety::pl_text(Some(p)));
                ui.label(RichText::new(tr_fmt!("reached: PL {}", safety::pl_text(e.achieved))).color(result_color(e.is_met())));
                if icons::button(ui, Icon::Delete, tr("Delete")).clicked() {
                    actions.push(Action::RemoveSafety(fi));
                }
            });
            egui::Grid::new(("sf_subs", fi)).striped(true).spacing([8.0, 3.0]).show(ui, |ui| {
                for h in [tr("Subsystem"), tr("Devices"), tr("Second channel"), tr("Category"), tr("DCavg (%)"), tr("Operations / year"), tr("MTTFd (years)"), tr("CCF"), tr("PL"), ""] {
                    ui.label(RichText::new(h).strong());
                }
                ui.end_row();
                for (si, (s, r)) in f.subsystems.iter_mut().zip(&e.subsystems).enumerate() {
                    ui.add(egui::TextEdit::singleline(&mut s.name).desired_width(90.0));
                    for (k, list, hint, tip) in [(0, &mut s.devices, "-S1 -K1", tr("Devices of a channel")), (1, &mut s.channel2, "-K2", tr("Devices of the second channel; empty = like the first"))] {
                        let (resp, typed) = typed_text(ui, ("sf_devices", fi, si, k), &list.join(" "), |t| parse_tags(t).join(" "), hint, 120.0);
                        resp.on_hover_text(tip);
                        if let Some(text) = typed {
                            *list = parse_tags(&text);
                        }
                    }
                    combo(ui, ("sf_cat", fi, si), &mut s.category, &Category::ALL, |c| c.title().into());
                    ui.add(egui::DragValue::new(&mut s.dc).speed(1.0).range(0.0..=100.0).clamp_existing_to_range(false)).on_hover_text(tr_fmt!("0 = from the DC of the devices ({} %)", format!("{:.0}", r.dc)));
                    ui.add(egui::DragValue::new(&mut s.operations).speed(100.0).range(0.0..=1e8).clamp_existing_to_range(false));
                    ui.add(egui::DragValue::new(&mut s.mttfd).speed(1.0).range(0.0..=2500.0).clamp_existing_to_range(false)).on_hover_text(tr("0 = from the devices"));
                    ui.checkbox(&mut s.ccf, "").on_hover_text(tr("Measures against common cause failure (at least 65 points)"));
                    let text = r.mttfd.map(|m| format!("{} · MTTFd {m:.0}", safety::pl_text(r.pl))).unwrap_or_else(|| safety::pl_text(r.pl));
                    let label = ui.label(RichText::new(text).color(result_color(r.problems.is_empty() && r.pl.is_some())));
                    let hints: Vec<&str> = r.problems.iter().chain(&r.notes).map(String::as_str).collect();
                    if !hints.is_empty() {
                        label.on_hover_text(hints.join("\n"));
                    }
                    if icons::button(ui, Icon::Delete, tr("Delete")).clicked() {
                        actions.push(Action::RemoveSubsystem(fi, si));
                    }
                    ui.end_row();
                }
            });
            if icons::text_button(ui, Icon::Plus, tr("Subsystem")).clicked() {
                actions.push(Action::AddSubsystem(fi));
            }
        }
    }

    fn rules_tab(&mut self, ctx: &egui::Context, ui: &mut egui::Ui, el: &mut Electrical, jump: &mut Option<(usize, u64)>, report: &mut Option<ReportId>, actions: &mut Vec<Action>) {
        ui.label(RichText::new(tr("Rule libraries")).strong());
        for lib in rules::library() {
            let mut on = el.standards.contains(&lib.id);
            ui.horizontal_wrapped(|ui| {
                if ui.checkbox(&mut on, RichText::new(&lib.name).strong()).changed() {
                    actions.push(Action::Library(lib.id.clone(), on));
                }
                ui.label(&lib.description);
                ui.weak(&lib.source);
            });
        }
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr("Customer rule sets")).strong());
            if icons::text_button(ui, Icon::Plus, tr("Rule set")).clicked() {
                actions.push(Action::AddRuleSet);
            }
            if icons::text_button(ui, Icon::FolderOpen, tr("Import…")).clicked() {
                self.io.open(ctx, Purpose::RuleSets);
            }
            if ui.add_enabled_ui(!self.session.prj.electrical.rule_sets.is_empty(), |ui| icons::text_button(ui, Icon::Save, tr("Export…"))).inner.clicked() {
                let json = rules::export(&self.session.prj.electrical.rule_sets);
                self.export(ctx, "rule_sets.json".into(), (tr("OpenECraft rule sets"), "json"), json);
            }
        });
        for (i, r) in el.rule_sets.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                ui.checkbox(&mut r.active, "").on_hover_text(tr("Verify the project against it"));
                let selected = self.electrical_ui.rule_set == Some(i);
                if ui.selectable_label(selected, if r.name.is_empty() { "?" } else { r.name.as_str() }).clicked() {
                    self.electrical_ui.rule_set = if selected { None } else { Some(i) };
                }
                ui.weak(tr_fmt!("{} checks", r.checks.len()));
                ui.weak(&r.source);
                if icons::button(ui, Icon::Delete, tr("Delete")).clicked() {
                    actions.push(Action::RemoveRuleSet(i));
                }
            });
        }
        if let Some((ri, r)) = self.electrical_ui.rule_set.and_then(|i| Some((i, el.rule_sets.get_mut(i)?))) {
            ui.separator();
            rule_set_editor(ui, ri, r, actions);
        }
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(RichText::new(ReportKind::Verification.title()).strong());
            if icons::text_button(ui, Icon::Report, tr("Report")).clicked() {
                *report = Some(ReportKind::Verification.into());
            }
        });
        if let Some(t) = self.session.report(ReportKind::Verification) {
            table_grid(ui, "el_verify", &t, jump);
        }
    }

    /// Customer rule sets from a file: replace those of the same name, as one undo step.
    pub(super) fn import_rule_sets(&mut self, ctx: &egui::Context, text: &str) {
        match rules::import(text) {
            Ok(sets) => {
                let n = sets.len();
                self.electrical_step("rule_sets", |el| merge_rule_sets(el, sets));
                self.notify(ctx, tr_fmt!("Imported {} rule sets", n));
            }
            Err(e) => self.notify_error(ctx, e),
        }
    }
}

fn rule_set_editor(ui: &mut egui::Ui, ri: usize, r: &mut RuleSet, actions: &mut Vec<Action>) {
    egui::Grid::new("rs_head").num_columns(2).show(ui, |ui| {
        ui.label(tr("Name"));
        ui.add(egui::TextEdit::singleline(&mut r.name).desired_width(240.0));
        ui.end_row();
        ui.label(tr("Source"));
        ui.add(egui::TextEdit::singleline(&mut r.source).hint_text(tr("Customer, plant or standard")).desired_width(240.0));
        ui.end_row();
        ui.label(tr("Description"));
        ui.add(egui::TextEdit::singleline(&mut r.description).desired_width(400.0));
        ui.end_row();
    });
    ui.collapsing(tr("Limits"), |ui| {
        let l: &mut LimitOverrides = &mut r.limits;
        egui::Grid::new("rs_limits").num_columns(2).show(ui, |ui| {
            limit_num(ui, tr("Voltage drop"), &mut l.voltage_drop, 5.0, " %", 0.1);
            limit_num(ui, tr("Disconnection of final circuits"), &mut l.disconnect_final, 0.4, " s", 0.01);
            limit_num(ui, tr("Disconnection of distribution circuits"), &mut l.disconnect_distribution, 5.0, " s", 0.1);
            limit_num(ui, tr("Smallest cross-section of power circuits"), &mut l.min_cross_section_power, 1.5, " mm²", 0.05);
            limit_num(ui, tr("Smallest cross-section of control circuits"), &mut l.min_cross_section_control, 0.5, " mm²", 0.05);
            limit_num(ui, tr("Load reserve"), &mut l.load_reserve, 20.0, " %", 1.0);
            limit_num(ui, tr("Highest phase unbalance"), &mut l.max_unbalance, 20.0, " %", 1.0);
            limit_flag(ui, tr("Total selectivity"), &mut l.total_selectivity);
            limit_flag(ui, tr("Shielded drive cables"), &mut l.shield_drive_cables);
            limit_flag(ui, tr("Shielded analogue cables"), &mut l.shield_analog_cables);
            limit_flag(ui, tr("Surge protection"), &mut l.surge_protection);
        });
    });
    ui.label(RichText::new(tr("Checks")).strong());
    ui.weak(tr("Every item of the scope that meets the conditions must meet the requirement."));
    for (ci, c) in r.checks.iter_mut().enumerate() {
        ui.group(|ui| {
            ui.horizontal_wrapped(|ui| {
                combo(ui, ("ck_scope", ci), &mut c.scope, &Scope::ALL, |s| s.title().into());
                combo(ui, ("ck_level", ci), &mut c.level, &Level::ALL, |l| l.title().into());
                ui.add(egui::TextEdit::singleline(&mut c.message).hint_text(tr("Message")).desired_width(320.0));
                if icons::button(ui, Icon::Delete, tr("Delete")).clicked() {
                    actions.push(Action::RemoveCheck(ri, ci));
                }
            });
            let scope = c.scope;
            for (wi, w) in c.when.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(tr("if"));
                    condition_edit(ui, ("ck_when", ci, wi), w, scope);
                    if icons::button(ui, Icon::Close, tr("Remove")).clicked() {
                        actions.push(Action::RemoveCondition(ri, ci, wi));
                    }
                });
            }
            ui.horizontal(|ui| {
                ui.label(tr("then"));
                condition_edit(ui, ("ck_req", ci), &mut c.require, scope);
                if icons::text_button(ui, Icon::Plus, tr("Condition")).clicked() {
                    actions.push(Action::AddCondition(ri, ci));
                }
            });
        });
    }
    if icons::text_button(ui, Icon::Plus, tr("Check")).clicked() {
        actions.push(Action::AddCheck(ri));
    }
}

#[cfg(test)]
mod tests;
