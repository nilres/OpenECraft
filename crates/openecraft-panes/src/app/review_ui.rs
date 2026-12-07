//! Review: comments with status and replies, redline / greenline markup (the
//! "Review" tab of the navigator and the review tools of the toolbar).

use openecraft_core::review::{Hit, Pen, Status};
use egui::Color32;

#[derive(Default)]
pub struct ReviewUi {
    pub selected: Option<Hit>,
    /// List the comments of all pages, not only of the current one.
    pub all_pages: bool,
    /// Also list resolved and rejected comments.
    pub show_done: bool,
    pub pen: Pen,
    pub reply: String,
    /// Text of the next text markup.
    pub markup_text: String,
}

pub fn status_color(s: Status) -> Color32 {
    match s {
        Status::Open => crate::style::lock(),
        Status::InProgress => Color32::from_rgb(70, 130, 220),
        Status::Resolved => crate::style::ok(),
        Status::Rejected => Color32::GRAY,
    }
}

pub fn pen_color(pen: Pen) -> Color32 {
    match pen {
        Pen::Red => Color32::from_rgb(220, 40, 40),
        Pen::Green => Color32::from_rgb(30, 160, 70),
    }
}
