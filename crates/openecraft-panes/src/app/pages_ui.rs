//! Plot frames and page templates (tabs of the forms window), the "save page as
//! template" dialog and the files of document pages.

use openecraft_core::frame::PlotFrame;
use egui::{vec2, Color32, Sense};

#[derive(Default)]
pub struct PagesUi {
    /// Name of the frame shown in the plot frame tab.
    pub frame: String,
    /// New name of the edited frame.
    pub rename: String,
    /// Name entered in the "save page as template" dialog (open while set).
    pub template_name: Option<String>,
    /// Document page that gets the next loaded file; `None`: a new page.
    pub replace_document: Option<usize>,
}

pub enum TemplateAction {
    Import,
    Export,
}

/// The selected frame, including authored artwork and live page fields.
pub fn frame_preview(ui: &mut egui::Ui, f: &PlotFrame, prj: &openecraft_core::model::Project, page_i: usize) {
    let (w, h) = f.size();
    let k = (220.0 / w).min(160.0 / h);
    let (resp, painter) = ui.allocate_painter(vec2(w * k + 4.0, h * k + 4.0), Sense::hover());
    let o = resp.rect.min + vec2(2.0, 2.0);
    painter.rect_filled(egui::Rect::from_min_size(o, vec2(w*k,h*k)), 0.0, Color32::WHITE);
    let pal = crate::editor::Palette::new(false);
    let mut draw = crate::editor::EguiDraw { painter: &painter, origin: o, zoom: k, pal: &pal, force: None, mirror: None, textures: None, links: Vec::new() };
    openecraft_core::render::draw_plot_frame(&mut draw, prj, page_i, f);
}
