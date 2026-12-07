//! The Insert center pane (see `crate::insert_center`): search, favorites, recently
//! used, and the tree of symbols, macros, devices and unplaced functions. A click starts
//! placing; a symbol, device or unplaced function dragged into the page is placed once
//! at the drop point and the tool stays.

use super::*;
use crate::insert_center::Entry;

impl Entry {
    /// The key of a symbol entry, as the editor places it.
    pub fn symbol_key(&self, prj: &Project) -> Option<&'static str> {
        match self {
            Entry::Symbol(k) => prj.next_picker_symbol(k),
            _ => None,
        }
    }
}

/// What a row of the Insert center asks for.
pub enum Pick {
    Insert(Entry),
    Favorite(Entry),
    /// A favorite and the one to put it before (`None`: the end).
    MoveFavorite(String, Option<String>),
    Variant(String, String),
    Unplaced(openecraft_core::unplaced::Unplaced),
}

/// The device list stops after this many parts (the search narrows it).
pub const DEVICES_SHOWN: usize = 200;

/// Reserve the entire list, but create widgets only where the parent scroll area clips it.
pub fn visible_rows(ui: &mut egui::Ui, height: f32, count: usize, mut row: impl FnMut(&mut egui::Ui, usize)) {
    let stride = height + ui.spacing().item_spacing.y;
    let size = egui::vec2(ui.available_width(), (stride * count as f32 - ui.spacing().item_spacing.y).max(0.0));
    let rect = egui::Rect::from_min_size(ui.cursor().min, size);
    let clip = ui.clip_rect();
    if rect.intersects(clip) {
        let start = ((clip.top() - rect.top()) / stride).floor().max(0.0) as usize;
        let end = (((clip.bottom() - rect.top()) / stride).ceil().max(0.0) as usize).min(count);
        ui.skip_ahead_auto_ids(start);
        for index in start..end {
            let top = rect.top() + index as f32 * stride;
            let row_rect = egui::Rect::from_min_size(egui::pos2(rect.left(), top), egui::vec2(size.x, height));
            let mut child = ui.new_child(egui::UiBuilder::new().id_salt(index).max_rect(row_rect));
            child.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
            row(&mut child, index);
        }
        ui.skip_ahead_auto_ids(count - end);
    } else {
        ui.skip_ahead_auto_ids(count);
    }
    ui.allocate_space(size);
}
