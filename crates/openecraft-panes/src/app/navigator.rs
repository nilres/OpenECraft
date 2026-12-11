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
    /// Ctrl+click (`false`) or Shift+click (`true`) on a page: marks it with others.
    Mark(usize, bool),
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

/// The pages marked in the page list (Ctrl+click, Shift+click), by their places: copied
/// and duplicated together. Forgotten when the number of pages changes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PageMarks {
    marked: std::collections::BTreeSet<usize>,
    count: usize,
}

impl PageMarks {
    /// A click on page `i` of `count` pages, `current` shown: Ctrl marks or unmarks it
    /// (the current page is marked with the first), Shift marks the pages from the
    /// current one to it, a plain click forgets the marks.
    pub fn click(&mut self, i: usize, current: usize, count: usize, ctrl: bool, shift: bool) {
        if self.count != count {
            self.marked.clear();
            self.count = count;
        }
        if shift {
            self.marked = (current.min(i)..=current.max(i)).collect();
        } else if ctrl {
            if self.marked.is_empty() {
                self.marked.insert(current);
            }
            if !self.marked.remove(&i) {
                self.marked.insert(i);
            }
        } else {
            self.marked.clear();
        }
    }

    /// Whether page `i` of `count` pages is marked.
    pub fn is_marked(&self, i: usize, count: usize) -> bool {
        self.count == count && self.marked.contains(&i)
    }

    /// The pages chosen: those marked, else the page `current`.
    pub fn chosen(&self, current: usize, count: usize) -> Vec<usize> {
        let marked: Vec<usize> = self.marked.iter().copied().filter(|&i| self.count == count && i < count).collect();
        match (marked.is_empty(), current < count) {
            (false, _) => marked,
            (true, true) => vec![current],
            (true, false) => Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests;
