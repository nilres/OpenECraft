//! The navigator tabs: pages, devices, connections, cables, layers, check, review,
//! unplaced functions, strips / plugs and PLC (each a docked pane).

use super::*;

/// What a row of the page list asks for.
pub enum PageAction {
    None,
    Goto(usize),
    Properties(usize),
    Lock(openecraft_core::collab::Target, bool),
    Table,
    Section(sections_ui::SectionAction),
    /// A page command on this page (new page after it, delete, renumber).
    Run(usize, crate::commands::Cmd),
    /// Copies the page into another open project.
    CopyTo(usize, u32),
}

impl PageAction {
    pub fn or(self, other: PageAction) -> PageAction {
        match self {
            PageAction::None => other,
            a => a,
        }
    }
}

/// The devices of the levels of the structure tree, each with the levels below it.
pub fn device_nodes(ui: &mut egui::Ui, nodes: &[openecraft_view::Node<&String>], device: &mut dyn FnMut(&mut egui::Ui, &String)) {
    for node in nodes {
        let title = if node.structure.is_empty() { tr("(no structure)").to_string() } else { node.title.clone() };
        egui::CollapsingHeader::new(RichText::new(title).strong()).id_salt(("structure", node.structure.as_str())).default_open(true).show(ui, |ui| {
            for tag in &node.items {
                device(ui, tag);
            }
            device_nodes(ui, &node.children, device);
        });
    }
}
