//! Moving inputs and outputs to other points of the PLC cards (F10.5): the point, its target, the preview and the move.

use super::{plc_run, Action, PlcOut};
use crate::session::Session;
use egui::RichText;
use openecraft_api::Plugins;
use openecraft_core::plc::moving::{places, Place};
use openecraft_i18n::{tr, tr_fmt};
use serde_json::{json, Value};

#[derive(Default)]
pub(super) struct Form {
    /// Card and point of what is moved and of the target.
    from: [String; 2],
    to: [String; 2],
    /// Only the point itself, not the others of its channel.
    alone: bool,
    swap: bool,
    /// The points of the project at a revision.
    places: Option<(u64, Vec<Place>)>,
    /// The arguments of the preview shown, the revision of the project it was made of and the answer.
    preview: Option<(Value, u64, Value)>,
}

impl Form {
    /// The arguments of the command; none until both points are chosen.
    fn args(&self) -> Option<Value> {
        let ([_, from], [_, to]) = (&self.from, &self.to);
        (!from.is_empty() && !to.is_empty() && from != to).then(|| json!({ "from": from, "to": to, "channels": !self.alone, "swap": self.swap }))
    }
}

/// The points a function can be moved to from `from`: of its kind, and free unless points are exchanged.
fn targets<'a>(all: &'a [Place], from: &str, swap: bool) -> Vec<&'a Place> {
    let Some(source) = all.iter().find(|p| p.name() == from) else { return Vec::new() };
    all.iter().filter(|p| p.name() != from && (swap || p.is_free()) && source.takes(p)).collect()
}

/// A choice of the card and one of its points among `offered`.
fn choose(ui: &mut egui::Ui, id: &str, value: &mut [String; 2], offered: &[&Place]) {
    let [card, point] = value;
    let mut cards: Vec<String> = offered.iter().map(|p| p.card.clone()).collect();
    cards.dedup();
    let before = card.clone();
    super::combo(ui, (id, "card"), card, &cards, 110.0);
    if *card != before || !offered.iter().any(|p| p.card == *card && p.name() == *point) {
        point.clear();
    }
    let text = |p: &Place| [p.designation.as_str(), &p.address, &p.symbolic, &p.text].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join("  ");
    let shown = offered.iter().find(|p| p.name() == *point).map(|p| text(p)).unwrap_or_default();
    egui::ComboBox::from_id_salt((id, "point")).width(220.0).selected_text(shown).show_ui(ui, |ui| {
        for p in offered.iter().filter(|p| p.card == *card) {
            ui.selectable_value(point, p.name(), text(p));
        }
    });
}

pub(super) fn show(session: &Session, form: &mut Form, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
    let rev = session.history.rev;
    if form.places.as_ref().is_none_or(|(of, _)| *of != rev) {
        form.places = Some((rev, places(&session.prj)));
    }
    let all = form.places.take().map(|(_, p)| p).unwrap_or_default();
    if all.iter().any(|p| !p.is_free()) {
        openecraft_ui::ui_kit::card(ui, |ui| {
            ui.label(RichText::new(tr("Move inputs and outputs")).strong());
            ui.weak(tr("The drawn point keeps its place, its wires, its symbolic address and its text; it takes the designation and the address of the target."));
            ui.horizontal_wrapped(|ui| {
                ui.label(tr("Point"));
                choose(ui, "plcmovefrom", &mut form.from, &all.iter().filter(|p| !p.is_free()).collect::<Vec<_>>());
                ui.label(tr("Target"));
                choose(ui, "plcmoveto", &mut form.to, &targets(&all, &form.from[1], form.swap));
            });
            if all.iter().any(|p| p.name() == form.from[1] && p.is_fail_safe()) {
                ui.weak(tr("The point is fail-safe: only points of safety cards are offered as its target."));
            }
            let mut channels = !form.alone;
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut channels, tr("Whole channel")).on_hover_text(tr("The other points with the same channel designation move too"));
                ui.checkbox(&mut form.swap, tr("Exchange with a point in use"));
            });
            form.alone = !channels;
            let args = form.args();
            // A preview of another choice or of an earlier state of the project is none of this one.
            if form.preview.as_ref().is_some_and(|(of, at, _)| Some(of) != args.as_ref() || *at != rev) {
                form.preview = None;
            }
            ui.horizontal(|ui| {
                if ui.add_enabled(args.is_some(), egui::Button::new(tr("Preview"))).clicked() {
                    if let Some(mut args) = args.clone() {
                        args["dry_run"] = true.into();
                        actions.push(Action::MovePoints(args));
                    }
                }
                if ui.add_enabled(args.is_some(), egui::Button::new(tr("Move"))).clicked() {
                    actions.extend(args.map(Action::MovePoints));
                }
            });
            if let Some((_, _, answer)) = &form.preview {
                preview(answer, ui);
            }
        });
    }
    form.places = Some((rev, all));
}

/// The names a move leaves outdated, in one line.
fn outdated(answer: &Value) -> Option<String> {
    let names: Vec<&str> = answer["outdated"].as_array()?.iter().filter_map(Value::as_str).collect();
    (!names.is_empty()).then(|| tr_fmt!("Numbered with the data of these points, now outdated: {}", names.join(", ")))
}

/// The safety channel pairs a move takes apart, in one line.
fn parted(answer: &Value) -> Option<String> {
    let pairs: Vec<&str> = answer["parted_pairs"].as_array()?.iter().filter_map(Value::as_str).collect();
    (!pairs.is_empty()).then(|| tr_fmt!("Safety channel pairs no longer on one channel: {}", pairs.join(", ")))
}

fn preview(answer: &Value, ui: &mut egui::Ui) {
    egui::Grid::new("plcmoving").striped(true).num_columns(4).show(ui, |ui| {
        for h in [tr("Symbolic address"), tr("Function text"), tr("Point"), tr("Address")] {
            ui.label(RichText::new(h).strong());
        }
        ui.end_row();
        for m in answer["moved"].as_array().into_iter().flatten() {
            let text = |key: &str| m[key].as_str().unwrap_or_default();
            ui.label(text("symbolic"));
            ui.label(text("function_text"));
            ui.label(format!("{} -> {}", text("from"), text("to")));
            ui.label(format!("{} -> {}", text("from_address"), text("to_address")));
            ui.end_row();
        }
    });
    for text in parted(answer).into_iter().chain(outdated(answer)) {
        ui.colored_label(ui.visuals().warn_fg_color, text);
    }
}

/// Runs the command with `args`: a preview is kept to be shown, a move tells how many points it moved.
pub(super) fn run(session: &mut Session, plugins: &Plugins, form: &mut Form, mut args: Value, out: &mut PlcOut) {
    let dry = args["dry_run"] == true;
    let answer = plc_run(session, plugins, out, "move_plc_points", args.clone());
    form.preview = None;
    let Some(answer) = answer else { return };
    if dry {
        if let Some(a) = args.as_object_mut() {
            a.remove("dry_run");
        }
        form.preview = Some((args, session.history.rev, answer));
        return;
    }
    (form.from, form.to) = Default::default();
    out.told.push(Ok(tr_fmt!("{} inputs and outputs moved", answer["moved"].as_array().map_or(0, Vec::len))));
    out.told.extend(parted(&answer).into_iter().chain(outdated(&answer)).map(Err));
}

#[cfg(test)]
mod tests;
