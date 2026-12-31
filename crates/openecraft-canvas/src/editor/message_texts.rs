//! The errors and warnings of the project check written beside the objects they are about (roadmap F15.4): on the
//! screen only, never printed or exported. A text goes with its message.

use super::Editor;
use egui::{pos2, vec2, Align, Color32, FontId, Painter, Rect, Stroke, StrokeKind};
use openecraft_core::issue::{Issue, Severity};
use openecraft_core::model::Project;

/// The messages of the page they were last read for, by object.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MessageTexts {
    page: u64,
    texts: Vec<(u64, Severity, String)>,
}

impl MessageTexts {
    /// Reads the open errors and warnings about objects of the page. While the messages are of an earlier state
    /// (`current` false) those of the page read last stay: their objects are known by id.
    pub fn follow(&mut self, prj: &Project, page_i: usize, issues: &[Issue], current: bool) {
        let page = prj.pages[page_i].id;
        if !current {
            if self.page != page {
                *self = MessageTexts { page, texts: Vec::new() };
            }
            return;
        }
        self.page = page;
        self.texts.clear();
        for i in issues.iter().filter(|i| !i.accepted && i.severity != Severity::Info) {
            if let Some((_, id)) = i.target.filter(|t| t.0 == page_i && t.1 != 0) {
                self.texts.push((id, i.severity, i.message()));
            }
        }
        // Errors above warnings, else in the order of the messages.
        self.texts.sort_by_key(|t| t.1);
    }
}

/// `rect` moved down until it lies on none of `taken`.
fn free_place(mut rect: Rect, taken: &[Rect]) -> Rect {
    while let Some(other) = taken.iter().filter(|o| o.intersects(rect)).max_by(|a, b| a.max.y.total_cmp(&b.max.y)) {
        rect = rect.translate(vec2(0.0, other.max.y - rect.min.y + 1.0));
    }
    rect
}

impl Editor {
    /// Writes the messages beside their objects: to the right of each, below another text that is there already.
    pub(super) fn paint_message_texts(&self, painter: &Painter, rect: Rect, paper: Color32, prj: &Project, page_i: usize) {
        if self.message_texts.texts.is_empty() {
            return;
        }
        let symbols = prj.symbol_table();
        let font = FontId::proportional((2.5 * self.zoom).clamp(9.0, 15.0));
        let mut taken: Vec<Rect> = Vec::new();
        for (id, severity, text) in &self.message_texts.texts {
            // An object deleted since the check has no place.
            let Some(bounds) = openecraft_core::ops::item_bounds(&symbols, &prj.pages[page_i], *id) else { continue };
            let color = if *severity == Severity::Error { crate::style::error() } else { crate::style::warning() };
            let mut job = egui::text::LayoutJob::simple(text.clone(), font.clone(), color, (70.0 * self.zoom).clamp(160.0, 360.0));
            job.halign = Align::LEFT;
            let galley = painter.layout_job(job);
            let corner = self.w2s(rect, openecraft_core::geom::p(bounds.max.x, bounds.min.y));
            let place = free_place(Rect::from_min_size(pos2(corner.x + 6.0, corner.y), galley.size() + vec2(6.0, 2.0)), &taken);
            taken.push(place);
            if !place.intersects(rect) {
                continue;
            }
            painter.rect(place, 2.0, paper.gamma_multiply(0.9), Stroke::new(1.0, color), StrokeKind::Inside);
            painter.galley(place.min + vec2(3.0, 1.0), galley, color);
        }
    }
}

#[cfg(test)]
mod tests;
