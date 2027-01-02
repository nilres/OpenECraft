//! The offer to give a changed wire number to the other connections that still have the old one (roadmap F06.7), in the
//! Connections pane and in the properties of a wire and of a connection definition point.

use super::*;
use openecraft_core::wirenum;

const COMMAND: &str = "carry_over_wire_number";

/// The command that carries `from` over to `to`, with its arguments.
pub fn command(from: &str, to: &str) -> (&'static str, serde_json::Value) {
    (COMMAND, serde_json::json!({ "from": from, "to": to }))
}

/// How many connections would take `to` for `from`; none while no connection has `to` (the change was refused or undone).
pub(super) fn still_numbered(session: &Session, from: &str, to: &str) -> usize {
    let (prj, an) = (&session.prj, &session.analysis);
    let points = openecraft_core::conndef::Index::all(prj);
    if !wirenum::units(prj, &an.open).iter().any(|u| wirenum::number_in(prj, &points, u) == to) {
        return 0;
    }
    wirenum::carried(prj, &an.open, &an.netlist, from, to, None).0.len()
}

/// The offer for `n` connections: whether they take the number, once it is answered.
pub(super) fn card(ui: &mut egui::Ui, n: usize, from: &str, to: &str) -> Option<bool> {
    let mut answer = None;
    openecraft_ui::ui_kit::card(ui, |ui| {
        ui.label(super::counted(n, &tr_fmt!("1 other connection still has the wire number {}", from), tr_fmt!("{} other connections still have the wire number {}", n, from)));
        ui.horizontal(|ui| {
            if ui.button(tr_fmt!("Change to {}", to)).clicked() {
                answer = Some(true);
            }
            if ui.button(tr("Keep")).clicked() {
                answer = Some(false);
            }
        });
    });
    ui.add_space(6.0);
    answer
}

/// Where the keyboard is while a number is typed.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Focus {
    Gained,
    Held,
    Lost,
    Elsewhere,
}

/// A number typed letter by letter, or set by the button behind its field: the one before the first letter and the one at
/// the end.
#[derive(Clone, Debug, Default, PartialEq)]
struct Typing {
    /// The wire or the definition point.
    id: u64,
    from: String,
    to: Option<String>,
    /// For which analysis how many connections still have the old one.
    still: Option<(u64, usize)>,
}

impl Typing {
    /// After a frame of the field of `id`, which showed `was` and shows `now`.
    fn frame(self, id: u64, was: &str, now: &str, focus: Focus) -> Typing {
        let start = Typing { id, from: was.to_string(), ..Default::default() };
        let ended = |t: Typing| {
            let to = (!t.from.is_empty() && !now.is_empty() && t.from != now).then(|| now.to_string());
            Typing { to, still: None, ..t }
        };
        match focus {
            Focus::Gained => start,
            // Changed without the keyboard: the button.
            Focus::Elsewhere if was != now => ended(start),
            _ if self.id != id => start,
            Focus::Lost => ended(self),
            Focus::Held | Focus::Elsewhere => self,
        }
    }
}

fn key() -> egui::Id {
    egui::Id::unique("carry_over_typing")
}

/// Follows the number field `r` of the wire or definition point `id`, which showed `was` before this frame and shows `now`.
pub fn follow(ui: &egui::Ui, id: u64, was: &str, now: &str, r: &egui::Response) {
    let focus = match () {
        () if r.gained_focus() => Focus::Gained,
        () if r.lost_focus() => Focus::Lost,
        () if r.has_focus() => Focus::Held,
        () => Focus::Elsewhere,
    };
    let kept = ui.data(|d| d.get_temp::<Typing>(key())).unwrap_or_default();
    ui.data_mut(|d| d.insert_temp(key(), kept.frame(id, was.trim(), now.trim(), focus)));
}

/// The offer after the number of `id` was changed in its field ([`follow`]), while it is `number`: the command to run, with
/// its arguments.
pub fn offer(ui: &mut egui::Ui, session: &Session, id: u64, number: &str) -> Option<(&'static str, serde_json::Value)> {
    let mut typing = ui.data(|d| d.get_temp::<Typing>(key())).filter(|t| t.id == id)?;
    let to = typing.to.clone().filter(|to| to == number.trim())?;
    let n = typing.still.filter(|s| s.0 == session.analysis.id).map_or_else(|| still_numbered(session, &typing.from, &to), |s| s.1);
    typing.still = Some((session.analysis.id, n));
    let answer = if n > 0 { card(ui, n, &typing.from, &to) } else { None };
    let run = (answer == Some(true)).then(|| command(&typing.from, &to));
    if answer.is_some() {
        typing.to = None;
    }
    ui.data_mut(|d| d.insert_temp(key(), typing));
    run
}

#[cfg(test)]
mod tests;
