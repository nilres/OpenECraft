//! Runs the commands of `crate::commands` for the ribbon, the backstage, the quick
//! access row, the context menus, the command search and the shortcuts: whether a
//! command can run now, whether a toggle is on, the entries of the menus that change
//! with the project, and the global shortcuts.


pub fn close_command_menu(ui: &egui::Ui) {
    // The same buttons appear in Settings, where close() would collapse the window.
    if egui::containers::menu::is_in_menu(ui) {
        ui.close();
    }
}
