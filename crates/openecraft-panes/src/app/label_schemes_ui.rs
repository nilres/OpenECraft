//! The label scheme of a mounting layout page in the page properties (roadmap F16.9): the scheme the page takes, and
//! the rules of the project's own ones, changed on a draft that Apply makes one step.

use super::edit_copy;
use super::windows::PageAt;
use openecraft_core::geom::P;
use openecraft_core::model::panel_labels::{LabelAnchor, LabelGround, LabelRule, LabelTurn, Labelled, PanelLabelScheme, KIND};
use openecraft_core::model::Project;
use openecraft_core::panel_labels;
use openecraft_i18n::{tr, tr_fmt};
use openecraft_session::session::Session;

/// What a click on the card asks for.
#[derive(Clone, Debug, PartialEq)]
pub enum LabelStep {
    /// The page takes the scheme (empty: the drawing chooses the labels).
    Choose(String),
    /// A new scheme of the project, which the page takes.
    New(PanelLabelScheme),
    /// The scheme of the project is as given.
    Set(PanelLabelScheme),
    /// The scheme leaves the project and the page.
    Remove(String),
}

/// The scheme being edited, with the one of the project it was made from.
#[derive(Clone, Default, PartialEq)]
struct Draft {
    from: PanelLabelScheme,
    now: PanelLabelScheme,
}

/// Runs a click of the card of `page` as one undo step.
pub fn run(session: &mut Session, page: PageAt, step: LabelStep) -> Result<(), String> {
    let command = if matches!(step, LabelStep::Choose(_)) { "set_page" } else { "set_panel_label_scheme" };
    edit_copy(session, command, |p| {
        let pi = page.find(p)?;
        match step {
            LabelStep::Choose(name) => p.pages[pi].label_scheme = name,
            LabelStep::New(scheme) => {
                p.pages[pi].label_scheme.clone_from(&scheme.name);
                panel_labels::set(p, scheme)?;
            }
            LabelStep::Set(scheme) => panel_labels::set(p, scheme)?,
            LabelStep::Remove(name) => {
                p.pages[pi].label_scheme.clear();
                panel_labels::remove(p, &name)?;
            }
        }
        Ok(())
    })
}

fn item_title(item: Labelled) -> &'static str {
    match item {
        Labelled::Device => tr("Devices"),
        Labelled::Rail => tr("Mounting rails"),
        Labelled::Duct => tr("Cable ducts"),
        Labelled::Busbar => tr("Busbars"),
        Labelled::Accessory => tr("Accessories"),
    }
}

fn turn_title(turn: LabelTurn) -> &'static str {
    match turn {
        LabelTurn::AsDrawn => tr("(automatic)"),
        LabelTurn::Horizontal => tr("Horizontal"),
        LabelTurn::Vertical => tr("Vertical"),
        LabelTurn::Fit => tr("Vertical where it fits only so"),
    }
}

fn anchor_title(anchor: Option<LabelAnchor>) -> &'static str {
    match anchor {
        None => tr("(automatic)"),
        Some(LabelAnchor::TopLeft) => tr("Top left"),
        Some(LabelAnchor::Top) => tr("Top"),
        Some(LabelAnchor::TopRight) => tr("Top right"),
        Some(LabelAnchor::Left) => tr("Left"),
        Some(LabelAnchor::Centre) => tr("Centre"),
        Some(LabelAnchor::Right) => tr("Right"),
        Some(LabelAnchor::BottomLeft) => tr("Bottom left"),
        Some(LabelAnchor::Bottom) => tr("Bottom"),
        Some(LabelAnchor::BottomRight) => tr("Bottom right"),
    }
}

/// A name for a copy of `name` that no scheme has.
fn free_name(prj: &Project, name: &str) -> String {
    let mut name = if name.is_empty() { tr("Labels").to_string() } else { tr_fmt!("{} (copy)", name) };
    while prj.library_panel_label_scheme(&name).is_some() {
        name.push('+');
    }
    name
}

/// The card of a page that takes the scheme `chosen`.
pub fn card(ui: &mut egui::Ui, prj: &Project, chosen: &str) -> Vec<LabelStep> {
    let mut steps = Vec::new();
    let title = |name: &str| if name.is_empty() { tr("(automatic)").to_string() } else { openecraft_canvas::with_standard(prj, KIND, name, name.to_string()) };
    let scheme = prj.library_panel_label_scheme(chosen);
    ui.horizontal_wrapped(|ui| {
        ui.label(tr("Label scheme")).on_hover_text(tr("What the labels of the devices, rails, ducts and accessories of a mounting layout show and how they are drawn"));
        let mut name = chosen.to_string();
        egui::ComboBox::from_id_salt("pglabels").selected_text(title(chosen)).show_ui(ui, |ui| {
            ui.selectable_value(&mut name, String::new(), title(""));
            for s in panel_labels::schemes(prj) {
                ui.selectable_value(&mut name, s.name.clone(), title(&s.name));
            }
        });
        if name != chosen {
            steps.push(LabelStep::Choose(name));
        }
        let hint = if scheme.is_some() { tr("New project scheme from the selected one") } else { tr("New project scheme") };
        if ui.button(if scheme.is_some() { tr("Copy") } else { tr("New") }).on_hover_text(hint).clicked() {
            let new = PanelLabelScheme { name: free_name(prj, chosen), rules: scheme.map(|s| s.rules.clone()).unwrap_or_default() };
            steps.push(LabelStep::New(new));
        }
    });
    let Some(scheme) = scheme else { return steps };
    if let Some(standard) = prj.shadowed(KIND, &scheme.name) {
        ui.colored_label(crate::style::lock(), tr_fmt!("The label scheme comes from the standard {}: copy it to change it", standard));
        return steps;
    }
    let id = egui::Id::unique(("label_scheme_draft", &scheme.name));
    // A draft of what the project no longer has starts over.
    let kept = ui.data(|d| d.get_temp::<Draft>(id)).filter(|d| d.from == *scheme);
    let mut draft = kept.unwrap_or_else(|| Draft { from: scheme.clone(), now: scheme.clone() });
    for item in Labelled::ALL {
        let mut rule = draft.now.rules.iter().find(|r| r.item == item).cloned().unwrap_or_else(|| LabelRule::new(item));
        let before = rule.clone();
        ui.push_id(item.key(), |ui| egui::CollapsingHeader::new(item_title(item)).show(ui, |ui| rule_ui(ui, &mut rule)));
        if rule != before {
            draft.now.rules.retain(|r| r.item != item);
            if !rule.is_as_drawn() {
                draft.now.rules.push(rule);
                draft.now.rules.sort_by_key(|r| r.item);
            }
        }
    }
    let changed = draft.now != draft.from;
    let fault = panel_labels::check(prj, &draft.now).err().filter(|_| changed);
    if let Some(e) = &fault {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    ui.horizontal(|ui| {
        if ui.add_enabled(changed && fault.is_none(), egui::Button::new(tr("Apply"))).on_hover_text(tr("Every page with this scheme follows")).clicked() {
            steps.push(LabelStep::Set(draft.now.clone()));
        }
        if ui.add_enabled(changed, egui::Button::new(tr("Discard"))).clicked() {
            draft.now = draft.from.clone();
        }
        let others = panel_labels::pages_with(prj, &scheme.name).len() > 1;
        if ui.add_enabled(!others, egui::Button::new(tr("Remove"))).on_disabled_hover_text(tr("Other pages use the scheme")).clicked() {
            steps.push(LabelStep::Remove(scheme.name.clone()));
        }
    });
    ui.data_mut(|d| d.insert_temp(id, draft));
    steps
}

/// The fields of one rule.
fn rule_ui(ui: &mut egui::Ui, rule: &mut LabelRule) {
    let mm = |ui: &mut egui::Ui, v: &mut f32| ui.add(egui::DragValue::new(v).speed(0.1).clamp_existing_to_range(false).suffix(" mm"));
    ui.checkbox(&mut rule.hidden, tr("No labels"));
    ui.add_enabled_ui(!rule.hidden, |ui| {
        egui::Grid::new("rule").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
            ui.label(tr("Text"));
            ui.add(egui::TextEdit::singleline(&mut rule.format).hint_text("item.label").desired_width(ui.available_width().max(140.0)))
                .on_hover_text(tr("A format, for example item.part or \"L = \" & item.length; the properties of the item are label, tag, short_tag, part, enclosure, cross_section, length, width, height and depth. Empty: as without a scheme"));
            ui.end_row();
            ui.label(tr("Text height"));
            ui.horizontal(|ui| {
                let mut fixed = rule.size.is_some();
                ui.checkbox(&mut fixed, tr("Fixed"));
                let mut size = rule.size.or(rule.min_size).unwrap_or(2.0);
                if fixed {
                    mm(ui, &mut size);
                    rule.size = Some(size);
                } else {
                    rule.size = None;
                    let mut least = rule.min_size.is_some();
                    ui.checkbox(&mut least, tr("At least"));
                    if least {
                        mm(ui, &mut size);
                    }
                    rule.min_size = least.then_some(size);
                }
            });
            ui.end_row();
            ui.label(tr("Colour"));
            ui.horizontal(|ui| {
                let mut on = rule.color.is_some();
                ui.checkbox(&mut on, "");
                let mut color = rule.color.unwrap_or_default();
                if on {
                    ui.color_edit_button_srgb(&mut color);
                }
                rule.color = on.then_some(color);
            });
            ui.end_row();
            ui.label(tr("Background"));
            ui.horizontal(|ui| {
                let color = if let LabelGround::Color(c) = rule.ground { c } else { [255; 3] };
                for (ground, title) in [(LabelGround::AsDrawn, tr("(automatic)")), (LabelGround::None, tr("None")), (LabelGround::Color(color), tr("Colour"))] {
                    ui.selectable_value(&mut rule.ground, ground, title);
                }
                if let LabelGround::Color(c) = &mut rule.ground {
                    ui.color_edit_button_srgb(c);
                }
            });
            ui.end_row();
            ui.label(tr("Direction"));
            egui::ComboBox::from_id_salt("turn").selected_text(turn_title(rule.turn)).show_ui(ui, |ui| {
                for turn in LabelTurn::ALL {
                    ui.selectable_value(&mut rule.turn, turn, turn_title(turn));
                }
            });
            ui.end_row();
            ui.label(tr("Position"));
            egui::ComboBox::from_id_salt("anchor").selected_text(anchor_title(rule.anchor)).show_ui(ui, |ui| {
                for anchor in std::iter::once(None).chain(LabelAnchor::ALL.map(Some)) {
                    ui.selectable_value(&mut rule.anchor, anchor, anchor_title(anchor));
                }
            });
            ui.end_row();
            if rule.anchor.is_some_and(|a| a != LabelAnchor::Centre) {
                ui.label(tr("Distance from the edge"));
                mm(ui, &mut rule.padding);
                ui.end_row();
            }
            ui.label(tr("Offset"));
            ui.horizontal(|ui| {
                let P { x, y } = &mut rule.offset;
                mm(ui, x);
                mm(ui, y);
            });
            ui.end_row();
        });
        if rule.item == Labelled::Device {
            ui.checkbox(&mut rule.no_numbers, tr("No numbers and no legend")).on_hover_text(tr("Prints a tag that does not fit its device too, instead of a number that the legend explains"));
        }
    });
}

#[cfg(test)]
mod tests;
