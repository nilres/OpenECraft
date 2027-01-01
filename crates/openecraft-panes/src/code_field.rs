//! The field of the wiring and the mounting assistant for a scanned or typed code. A scanner types the code and sends
//! Enter; the field is ready for the next one then.

use crate::style::WORKBENCH_TARGET;
use egui::Key;
use openecraft_i18n::{tr, tr_fmt};

/// `K` names what the assistant shows: a wire or an item.
#[derive(Default)]
pub struct CodeField<K> {
    text: String,
    last: Option<Last<K>>,
    /// The field takes the keyboard when it is drawn next.
    focus: bool,
}

/// The last code with its hits: the one shown, its place among them counted from 0, and how many there are.
struct Last<K> {
    code: String,
    shown: Option<K>,
    at: usize,
    hits: usize,
}

impl<K: Clone + PartialEq> CodeField<K> {
    /// Draws the field; gives the code to look for once it is complete. Enter in the empty field asks for the last one
    /// again, which goes on with its next hit.
    pub fn ui(&mut self, ui: &mut egui::Ui, hint: &str) -> Option<String> {
        let id = egui::Id::unique("workshop_code");
        if std::mem::take(&mut self.focus) {
            ui.memory_mut(|m| m.request_focus(id));
        }
        let edit = egui::TextEdit::singleline(&mut self.text).id(id).hint_text(tr("Scan or type a code")).desired_width(f32::INFINITY).min_size(egui::vec2(0.0, WORKBENCH_TARGET)).align(egui::Align2::LEFT_CENTER);
        let field = ui.add(edit).on_hover_text(hint);
        if let Some(Last { code, at, hits, .. }) = &self.last {
            match hits {
                0 => ui.colored_label(crate::style::warning(), tr_fmt!("Nothing has the code {}", code)),
                1 => ui.weak(code),
                _ => ui.weak(tr_fmt!("{}: {} of {}, Enter for the next one", code, at + 1, hits)),
            };
        }
        // Some scanners end with a tab.
        let blank = self.text.trim().is_empty();
        let done = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter) || (i.key_pressed(Key::Tab) && !blank));
        if !done {
            return None;
        }
        field.request_focus();
        // After a tab the next widget drawn takes it.
        self.focus = true;
        let text = std::mem::take(&mut self.text);
        if blank { self.last.as_ref().map(|l| l.code.clone()) } else { Some(text.trim().to_string()) }
    }

    /// Ready for the next code after a click elsewhere, if codes are scanned here at all.
    pub fn take_keyboard(&mut self) {
        self.focus = self.last.is_some();
    }

    /// Which of the `hits` of `code` is shown: for a new code the first of those with the least rank, for the same one
    /// again the hit after the one shown last.
    pub fn pick<R: Ord>(&mut self, code: &str, hits: &[(K, R)]) -> Option<usize> {
        let shown = self.last.as_ref().filter(|l| l.code == code).and_then(|l| hits.iter().position(|(k, _)| l.shown.as_ref() == Some(k)));
        let at = match shown {
            Some(at) => Some((at + 1) % hits.len()),
            None => (0..hits.len()).min_by_key(|&i| &hits[i].1),
        };
        self.last = Some(Last { code: code.to_string(), shown: at.map(|i| hits[i].0.clone()), at: at.unwrap_or(0), hits: hits.len() });
        at
    }
}

#[cfg(test)]
mod tests;
