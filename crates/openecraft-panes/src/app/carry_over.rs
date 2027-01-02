//! The offer to give a changed wire number to the other connections that still have the old one (roadmap F06.7), in the
//! Connections pane and in the properties of a wire and of a connection definition point.

use super::*;
use openecraft_core::wirenum;

const COMMAND: &str = "carry_over_wire_number";

/// The connections that take `to` for `from`, by a wire of each, without those with a wire on a page `kept` names by its id
/// (locked by another user, or outside the working section); and whether that left one out.
fn carried(session: &Session, kept: &dyn Fn(u64) -> bool, from: &str, to: &str) -> (Vec<u64>, bool) {
    let (prj, an) = (&session.prj, &session.analysis);
    let all = wirenum::carried(prj, &an.open, &an.netlist, from, to, None).0;
    let free: Vec<u64> = all.iter().filter(|c| !c.wires.iter().any(|w| kept(prj.pages[w.0].id))).filter_map(|c| Some(c.wires.first()?.1)).collect();
    let left = free.len() < all.len();
    (free, left)
}

/// The command that carries `from` over to `to` where the pages may be changed now, with its arguments; none where no
/// connection is left.
pub(super) fn command(session: &Session, kept: &dyn Fn(u64) -> bool, from: &str, to: &str) -> Option<(&'static str, serde_json::Value)> {
    let (wires, left) = carried(session, kept, from, to);
    if wires.is_empty() {
        return None;
    }
    let mut args = serde_json::json!({ "from": from, "to": to });
    if left {
        args["wires"] = wires.iter().map(u64::to_string).collect::<Vec<_>>().join(" ").into();
    }
    Some((COMMAND, args))
}

/// How many connections would take `to` for `from`; none while no connection has `to` (the change was refused or undone).
pub(super) fn still_numbered(session: &Session, kept: &dyn Fn(u64) -> bool, from: &str, to: &str) -> usize {
    let (prj, an) = (&session.prj, &session.analysis);
    let points = openecraft_core::conndef::Index::all(prj);
    if !wirenum::units(prj, &an.open).iter().any(|u| wirenum::number_in(prj, &points, u) == to) {
        return 0;
    }
    carried(session, kept, from, to).0.len()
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
/// the end. It belongs to its project: another one has wires of the same ids.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Typing {
    /// The window of the project, and the wire or the definition point.
    of: (u32, u64),
    from: String,
    to: Option<String>,
    /// For which analysis how many connections still have the old one.
    still: Option<(u64, usize)>,
}

impl Typing {
    /// Another project came in the place of `project`, or its window closed.
    pub fn forget_project(&mut self, project: u32) {
        if self.of.0 == project {
            *self = Typing::default();
        }
    }

    /// After a frame of the field of `of`, which showed `was` and shows `now`.
    fn frame(self, of: (u32, u64), was: &str, now: &str, focus: Focus) -> Typing {
        let start = Typing { of, from: was.to_string(), ..Default::default() };
        let ended = |t: Typing| {
            let to = (!t.from.is_empty() && !now.is_empty() && t.from != now).then(|| now.to_string());
            Typing { to, still: None, ..t }
        };
        match focus {
            Focus::Gained => start,
            // Changed without the keyboard: the button.
            Focus::Elsewhere if was != now => ended(start),
            _ if self.of != of => start,
            Focus::Lost => ended(self),
            Focus::Held | Focus::Elsewhere => self,
        }
    }
}

/// Follows the number field `r` of the wire or definition point `of` (with the window of its project), which showed `was`
/// before this frame and shows `now`.
pub fn follow(typing: &mut Typing, of: (u32, u64), was: &str, now: &str, r: &egui::Response) {
    let focus = match () {
        () if r.gained_focus() => Focus::Gained,
        () if r.lost_focus() => Focus::Lost,
        () if r.has_focus() => Focus::Held,
        () => Focus::Elsewhere,
    };
    *typing = std::mem::take(typing).frame(of, was.trim(), now.trim(), focus);
}

/// The offer after the number of `of` was changed in its field ([`follow`]), while it is `number`: the command to run, with
/// its arguments. Pages `kept` names are left out.
pub fn offer(ui: &mut egui::Ui, session: &Session, kept: &dyn Fn(u64) -> bool, typing: &mut Typing, of: (u32, u64), number: &str) -> Option<(&'static str, serde_json::Value)> {
    if typing.of != of {
        return None;
    }
    let to = typing.to.clone().filter(|to| to == number.trim())?;
    let n = typing.still.filter(|s| s.0 == session.analysis.id).map_or_else(|| still_numbered(session, kept, &typing.from, &to), |s| s.1);
    typing.still = Some((session.analysis.id, n));
    let answer = if n > 0 { card(ui, n, &typing.from, &to) } else { None };
    if answer.is_some() {
        typing.to = None;
    }
    // Asked anew: a page may have been locked since the offer was counted.
    answer.filter(|yes| *yes).and_then(|_| command(session, kept, &typing.from, &to))
}

#[cfg(test)]
mod tests;
