//! The grid size of the page shown (F02.6): a page that keeps a grid size of its own
//! (`Page::grid`) snaps to it, every other page to the user's, which comes back when the
//! editor leaves the page.

use crate::editor::Editor;

impl Editor {
    /// The user's grid size: the editor's, or the one put aside while a page shows its own.
    pub fn user_grid(&self) -> f32 {
        self.user_grid.unwrap_or(self.grid)
    }

    /// The grid size page `own` (the size it keeps, none) is snapped to, also before the editor
    /// has drawn it: [`Editor::grid`] follows the page only in `ui`.
    pub fn grid_for(&self, own: Option<f32>) -> f32 {
        own.unwrap_or(self.user_grid())
    }

    /// Sets the user's grid size; a page with a grid size of its own keeps showing that.
    pub fn set_user_grid(&mut self, grid: f32) {
        match &mut self.user_grid {
            Some(user) => *user = grid,
            None => self.grid = grid,
        }
    }

    /// Follows the grid size the page shown keeps (`own`, none: the user's applies).
    pub fn follow_page_grid(&mut self, own: Option<f32>) {
        match own {
            Some(g) => {
                self.user_grid.get_or_insert(self.grid);
                self.grid = g;
            }
            None => {
                if let Some(user) = self.user_grid.take() {
                    self.grid = user;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
