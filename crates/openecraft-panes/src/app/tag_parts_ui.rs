//! The dialog with the parts of a device tag, each in a field of its own (roadmap F04.6): the structure
//! identifiers in rows and the device, with every device above it, in a table.

use crate::session::Session;
use openecraft_api::Plugins;
use openecraft_core::model::Project;
use openecraft_core::properties::find_symbol;
use openecraft_core::structure::{self, Aspect, Dt};
use openecraft_core::tag_form;
use openecraft_core::tag_parts::{aspects, Level, TagForm};
use openecraft_core::tag_syntax::{Fault, Rules};
use openecraft_i18n::{tr, tr_fmt};
use openecraft_ui::icons::{self, Icon};

/// The dialog for the placed function `id`.
#[derive(Clone, Debug)]
pub struct Draft {
    pub id: u64,
    /// The tag when the dialog opened: another one since then closes it.
    pub old: String,
    pub form: TagForm,
    /// The tag as shown on the page, in the notation of the project; typing it fills the parts.
    pub typed: String,
    /// Why the last Apply was refused.
    pub error: Option<String>,
    /// The structure identifiers of the project with their descriptions, to choose from.
    known: Vec<(Aspect, String, String)>,
}

/// What the user answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Apply,
    Cancel,
}

fn here(prj: &Project, id: u64) -> Option<(Dt, String)> {
    let (page, s) = find_symbol(prj, id)?;
    Some((structure::scope(&prj.pages[page], s.pos), s.tag.clone()))
}

impl Draft {
    /// None for a symbol that is not there or has no tag of a device.
    pub fn new(prj: &Project, id: u64) -> Option<Draft> {
        let (here, old) = here(prj, id)?;
        let known = structure::overview(prj).into_iter().map(|u| (u.aspect, u.id, u.description)).collect();
        let typed = prj.structures.notation.show(&here.relative(&old));
        Some(Draft { id, form: TagForm::of(&old), old, typed, error: None, known })
    }

    /// Whether the function still has the tag the dialog opened with.
    pub fn is_current(&self, prj: &Project) -> bool {
        find_symbol(prj, self.id).is_some_and(|(_, s)| s.tag == self.old)
    }

    /// The tag was typed as a whole: the parts follow.
    pub fn read_typed(&mut self, prj: &Project) {
        if let Some((here, _)) = here(prj, self.id) {
            self.form = TagForm::of(&here.complete(&prj.structures.notation.read(self.typed.trim())));
        }
        self.error = None;
    }

    /// A part was edited: the tag as a whole follows, as long as the parts make one.
    pub fn show_parts(&mut self, prj: &Project) {
        if let (Some((here, _)), Ok(tag)) = (here(prj, self.id), tag_form::tag_of(prj, self.id, &self.form)) {
            self.typed = prj.structures.notation.show(&here.relative(&tag));
        }
        self.error = None;
    }

    /// Gives the function the tag as one undo step, by the command `change_tag_parts`.
    pub fn apply(&self, session: &mut Session, plugins: &Plugins) -> Result<(), String> {
        let mut form = self.form.clone();
        let device = form.device_mut().clone();
        let above: Vec<String> = form.levels[..form.levels.len() - 1].iter().map(Level::text).filter(|l| !l.is_empty()).collect();
        // The dialog checks the parts as they are; the command reads the devices above from their text.
        tag_form::tag_of(&session.prj, self.id, &self.form)?;
        let get = |a: Aspect| form.structure.get(a);
        let args = serde_json::json!({
            "id": self.id,
            "assignment": get(Aspect::Assignment),
            "function": get(Aspect::Function),
            "installation": get(Aspect::Installation),
            "location": get(Aspect::Location),
            "other": get(Aspect::Other),
            "above": above.join("-"),
            "digits": device.digits,
            "letters": device.letters,
            "counter": device.counter,
            "subcounter": device.subcounter,
        });
        super::plugins_ui::run_named(session, plugins, "change_tag_parts", args).map(|_| ())
    }
}

fn faults(ui: &mut egui::Ui, faults: &[Fault]) {
    for f in faults {
        ui.colored_label(crate::style::warning(), &f.reason);
    }
}

fn field(ui: &mut egui::Ui, text: &mut String, width: f32) -> bool {
    // The cell of a grid gives a field no more than the width it had, so the width is its least too.
    ui.add(egui::TextEdit::singleline(text).desired_width(width).min_size(egui::vec2(width, 0.0)).font(egui::TextStyle::Monospace)).changed()
}

/// The contents of the dialog. `tags`: whether a device has the tag.
pub fn tag_parts_form(ui: &mut egui::Ui, prj: &Project, draft: &mut Draft, tags: impl Fn(&str) -> bool) -> Option<Answer> {
    let notation = &prj.structures.notation;
    let rules = Rules::of(prj);
    let mut edited = false;
    egui::Grid::new("tag_parts_whole").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
        ui.label(tr("Tag as shown")).on_hover_text(tr("The tag as the page shows it, without what it takes from the page. Typed here, it fills the fields below."));
        if field(ui, &mut draft.typed, 220.0) {
            draft.read_typed(prj);
        }
        ui.end_row();
    });
    ui.separator();
    egui::Grid::new("tag_parts_structure").num_columns(4).spacing([10.0, 6.0]).show(ui, |ui| {
        for a in aspects() {
            ui.label(a.title());
            ui.monospace(notation.prefix(a));
            ui.horizontal(|ui| {
                edited |= field(ui, draft.form.structure.get_mut(a), 150.0);
                let known: Vec<_> = draft.known.iter().filter(|k| k.0 == a).collect();
                if !known.is_empty() {
                    egui::ComboBox::from_id_salt(("tag_parts_known", a.key())).selected_text("…").width(30.0).show_ui(ui, |ui| {
                        for (_, id, description) in known {
                            let text = if description.is_empty() { id.clone() } else { format!("{id}  {description}") };
                            if ui.selectable_label(draft.form.structure.get(a) == id, text).clicked() {
                                draft.form.structure.get_mut(a).clone_from(id);
                                edited = true;
                            }
                        }
                    })
                    .response
                    .on_hover_text(tr("Identifiers of the project"));
                }
            });
            ui.vertical(|ui| faults(ui, &rules.identifier_faults(a, draft.form.structure.get(a))));
            ui.end_row();
        }
    });
    ui.weak(tr("An identifier left empty is taken from the page or the structure box the function lies in."));
    ui.separator();
    let mut remove = None;
    egui::Grid::new("tag_parts_levels").num_columns(7).spacing([10.0, 6.0]).show(ui, |ui| {
        ui.label("");
        ui.strong(tr("Digits")).on_hover_text(tr("Digits before the letters"));
        ui.strong(tr("Letters"));
        ui.strong(tr("Counter"));
        ui.strong(tr("Subcounter")).on_hover_text(tr("Subcounter, the part after the point"));
        ui.end_row();
        let last = draft.form.levels.len().saturating_sub(1);
        for (i, level) in draft.form.levels.iter_mut().enumerate() {
            ui.label(if i == last { tr("Device") } else { tr("Device above") });
            for part in [&mut level.digits, &mut level.letters, &mut level.counter, &mut level.subcounter] {
                edited |= field(ui, part, 60.0);
            }
            if i < last && icons::button(ui, Icon::Delete, tr("Remove the device above from the tag")).clicked() {
                remove = Some(i);
            } else if i == last {
                ui.label("");
            }
            ui.vertical(|ui| faults(ui, &rules.level_faults(level)));
            ui.end_row();
        }
    });
    if let Some(i) = remove {
        draft.form.levels.remove(i);
        edited = true;
    }
    if ui.button(tr("Add a device above")).on_hover_text(tr("Nests the device in another one, as -K1 in -U1-K1")).clicked() {
        let at = draft.form.levels.len().saturating_sub(1);
        draft.form.levels.insert(at, Level::default());
    }
    if edited {
        draft.show_parts(prj);
    }
    ui.separator();
    let tag = tag_form::tag_of(prj, draft.id, &draft.form);
    match &tag {
        Ok(tag) => {
            ui.label(tr_fmt!("Complete tag: {}", notation.show(tag)));
            if *tag != draft.old {
                let shown = notation.show(tag);
                ui.weak(if tags(tag) { tr_fmt!("Moves this function to the existing device {}", shown) } else { tr_fmt!("Moves this function to the new device {}", shown) });
            }
        }
        Err(e) => {
            ui.colored_label(crate::style::error(), e);
        }
    }
    if let Some(e) = &draft.error {
        ui.colored_label(crate::style::error(), e);
    }
    let enter = ui.input(|i| i.key_pressed(egui::Key::Enter)) && !egui::Popup::is_any_open(ui.ctx());
    ui.horizontal(|ui| {
        let apply = ui.add_enabled(tag.is_ok(), egui::Button::new(tr("Apply"))).clicked() || (enter && tag.is_ok());
        let cancel = ui.button(tr("Cancel")).clicked();
        if cancel {
            Some(Answer::Cancel)
        } else {
            apply.then_some(Answer::Apply)
        }
    })
    .inner
}

#[cfg(test)]
mod tests;
