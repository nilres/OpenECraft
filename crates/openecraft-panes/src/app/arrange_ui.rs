//! Editing aids: typed coordinates, grid size, align and distribute, move the
//! selection by a distance, multiple copy.

use openecraft_i18n::tr;
use openecraft_core::arrange::Align;

/// Grid sizes offered (mm): those a page can keep.
pub const GRIDS: [f32; 5] = openecraft_core::model::Page::GRIDS;

pub struct ArrangeUi {
    pub coord: String,
    pub core_labels: Option<(u64, u64, bool, f32)>,
    pub show_move: bool,
    pub show_copy: bool,
    /// Distance of Move selection by (mm): nothing moves until one is typed.
    pub move_by: (f32, f32),
    /// Distance between the copies of Multiple copy (mm).
    pub copy_by: (f32, f32),
    pub count: usize,
}

impl Default for ArrangeUi {
    fn default() -> Self {
        ArrangeUi { core_labels: None, coord: String::new(), show_move: false, show_copy: false, move_by: (0.0, 0.0), copy_by: (0.0, 40.0), count: 3 }
    }
}

/// Move selection by and Multiple copy act only for a distance other than zero.
pub fn moves((dx, dy): (f32, f32)) -> bool {
    dx != 0.0 || dy != 0.0
}

pub fn align_title(a: Align) -> &'static str {
    match a {
        Align::Left => tr("Left edges"),
        Align::Center => tr("Horizontal centres"),
        Align::Right => tr("Right edges"),
        Align::Top => tr("Top edges"),
        Align::Middle => tr("Vertical centres"),
        Align::Bottom => tr("Bottom edges"),
    }
}
