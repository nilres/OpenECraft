//! The field of the wiring and the mounting assistant for a scanned or typed code. A scanner types the code and sends
//! Enter; the field is ready for the next one then.

use crate::style::WORKBENCH_TARGET;
use egui::Key;
use openecraft_i18n::{tr, tr_fmt};

#[derive(Default)]
pub struct CodeField {
    text: String,
    /// The last code with its hits: which one is shown, counted from 0, and how many there are.
    last: Option<(String, usize, usize)>,
}

impl CodeField {
    /// Draws the field; gives the code to look for once it is complete. Enter in the empty field asks for the last one
    /// again, which goes on with its next hit.
    pub fn ui(&mut self, ui: &mut egui::Ui, hint: &str) -> Option<String> {
        let edit = egui::TextEdit::singleline(&mut self.text).hint_text(tr("Scan or type a code")).desired_width(f32::INFINITY).min_size(egui::vec2(0.0, WORKBENCH_TARGET)).align(egui::Align2::LEFT_CENTER);
        let field = ui.add(edit).on_hover_text(hint);
        if let Some((code, at, n)) = &self.last {
            match n {
                0 => drop(ui.colored_label(crate::style::warning(), tr_fmt!("Nothing has the code {}", code))),
                1 => drop(ui.weak(code)),
                _ => drop(ui.weak(tr_fmt!("{}: {} of {}, Enter for the next one", code, at + 1, n))),
            }
        }
        // Some scanners end with a tab.
        let done = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter) || i.key_pressed(Key::Tab) && !self.text.trim().is_empty());
        if !done {
            return None;
        }
        field.request_focus();
        let text = std::mem::take(&mut self.text);
        if text.trim().is_empty() { self.last.as_ref().map(|l| l.0.clone()) } else { Some(text.trim().to_string()) }
    }

    /// Which of the hits of `code` is shown, by `open` those that still need work: the first of them for a new code,
    /// the next hit for the same one again.
    pub fn pick(&mut self, code: &str, open: &[bool]) -> Option<usize> {
        let n = open.len();
        let again = self.last.as_ref().filter(|(last, _, hits)| last == code && *hits == n).map(|(_, at, _)| *at);
        let at = again.map_or_else(|| open.iter().position(|o| *o).unwrap_or(0), |at| (at + 1) % n.max(1));
        self.last = Some((code.to_string(), at, n));
        (n > 0).then_some(at)
    }
}

#[cfg(test)]
mod tests;
