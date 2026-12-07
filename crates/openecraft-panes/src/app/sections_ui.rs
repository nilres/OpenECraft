//! Page sections in the editor: the section tree of the Pages navigator (pages and
//! sections are dragged within it, `page_dnd`) and the section properties window.

use super::*;

/// What the section tree or the section properties ask for.
pub enum SectionAction {
    NewPage(u64),
    NewSubsection(u64),
    Properties(u64),
    Move(u64, bool),
    Delete(u64),
    MovePage(usize, u64),
    /// A page into a section before one of its pages (`None`: after them).
    MovePageTo(usize, u64, Option<usize>),
    /// A section into a section before one of its subsections (`None`: after them).
    MoveSectionTo(u64, u64, Option<u64>),
    Number(u64, String),
    Parent(u64, u64),
}

/// The Section row of the page properties: the section chosen instead of `current`.
pub fn section_row(ui: &mut egui::Ui, choices: &[(u64, String)], current: u64, enabled: bool) -> Option<u64> {
    let mut out = None;
    ui.label(tr("Section"));
    let shown = choices.iter().find(|(id, _)| *id == current).map(|(_, t)| t.trim().to_string()).unwrap_or_default();
    ui.add_enabled_ui(enabled, |ui| {
        egui::ComboBox::from_id_salt("pgsection").selected_text(shown).show_ui(ui, |ui| {
            for (id, title) in choices {
                if ui.selectable_label(*id == current, title).clicked() && *id != current {
                    out = Some(*id);
                }
            }
        })
    })
    .response
    .on_hover_text(tr("The page name gets the section number"));
    ui.end_row();
    out
}
