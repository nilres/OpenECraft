//! The value sets, parameters and placeholders of a placed macro in Properties (roadmap 2.49, F12.3): the fields give the values to set by the command
//! `set_macro_values`, which changes the macro in place. Offered are the values that have a combination.

use super::symbol_inputs_ui::value_field;
use openecraft_core::macro_boxes::{self, MacroBox};
use openecraft_core::macro_class::{choice, MacroClassExt, VARIANT};
use openecraft_core::macros::{Macro, MacroKind, MacroLibrary};
use openecraft_core::model::macro_class::{ChildKind, ParameterKind, Values};
use openecraft_core::model::symlib::{InputKind, SymbolInput};
use openecraft_core::model::Project;
use openecraft_i18n::{tr, tr_fmt};
use openecraft_ui::icons::{self, Icon};
use openecraft_ui::ui_kit::{card, card_header};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// The placed macro all of `selection` belongs to; without a selection the one that is the page. `lib` has the macros
/// the project does not keep.
pub fn placed_macro<'a>(prj: &'a Project, lib: &'a MacroLibrary, page: usize, selection: &BTreeSet<u64>) -> Option<(&'a MacroBox, &'a Macro)> {
    prj.pages[page].macro_boxes.iter().filter(|b| b.made_by.is_none() && selection.iter().all(|id| b.items.contains(id))).find_map(|b| {
        let m = macro_boxes::to_change(prj, lib, b)?;
        (!selection.is_empty() || m.kind == MacroKind::Page).then_some((b, m))
    })
}

/// The macro `m` of the box `b` as the command that changes its values takes it, when the project does not have it.
pub fn to_hand(prj: &Project, b: &MacroBox, m: &Macro) -> Option<String> {
    macro_boxes::changeable(prj, b).is_none().then(|| MacroLibrary { macros: vec![m.clone()] }.to_json())
}

/// What the card works out of a placed macro, kept while neither it nor the project changes: both take the text of the
/// whole drawing.
struct Looked {
    of: (Macro, MacroBox, u64, openecraft_i18n::Lang),
    /// Why the box has to be updated first.
    stale: Option<String>,
    /// The placeholders of the drawing shown.
    placeholders: Vec<String>,
}

fn look(ui: &egui::Ui, prj: &Project, generation: u64, b: &MacroBox, m: &Macro) -> Arc<Looked> {
    let id = egui::Id::unique(("placed macro", b.id));
    let lang = openecraft_i18n::lang();
    if let Some(kept) = ui.data(|d| d.get_temp::<Arc<Looked>>(id)).filter(|l| l.of.0 == *m && l.of.1 == *b && l.of.2 == generation && l.of.3 == lang) {
        return kept;
    }
    let looked = Arc::new(Looked { of: (m.clone(), b.clone(), generation, lang), stale: macro_boxes::update_before(prj, b, m), placeholders: placeholders(b, m) });
    ui.data_mut(|d| d.insert_temp(id, looked.clone()));
    looked
}

/// The placeholders of the drawing the box `b` of `m` shows that are no parameters.
fn placeholders(b: &MacroBox, m: &Macro) -> Vec<String> {
    let given = given(b);
    let shown = m.complete(&given).ok().and_then(|c| c.values.get(VARIANT).cloned()).or_else(|| given.get(VARIANT).cloned()).unwrap_or_default();
    let parameters = m.parameter_list();
    let drawn = m.drawn(&shown);
    let names = drawn.as_ref().unwrap_or(m).value_names();
    names.into_iter().filter(|name| !parameters.iter().any(|p| p.name == *name)).collect()
}

/// The menu of the value sets of `m` that fit beside the values `given`; gives the values with the one chosen.
pub fn set_menu(ui: &mut egui::Ui, id: egui::Id, m: &Macro, given: &Values) -> Option<Values> {
    let mut chosen = None;
    let (mut now, mut fitting, mut refused) = (None, Vec::new(), Vec::new());
    for (set, values, why) in choice::value_sets(m, given) {
        match why {
            Some(why) => refused.push(format!("{}: {why}", set.name)),
            None => {
                if now.is_none() && values == *given {
                    now = Some(set.name.clone());
                }
                fitting.push((set.name.clone(), values));
            }
        }
    }
    egui::ComboBox::from_id_salt(id).selected_text(now.as_deref().unwrap_or(tr("value set…"))).show_ui(ui, |ui| {
        for (name, values) in fitting {
            if ui.selectable_label(now.as_ref() == Some(&name), &name).clicked() {
                chosen = Some(values);
            }
        }
    });
    if !refused.is_empty() {
        ui.weak(tr_fmt!("{} do not fit", refused.len())).on_hover_text(refused.join("\n"));
    }
    chosen
}

/// The macro that gives the input `input` of the placed symbol `id` its value, by a parameter of that name or a binding:
/// it is changed there, not at the symbol.
pub fn giver<'a>(prj: &'a Project, page: usize, id: u64, input: &str) -> Option<&'a str> {
    prj.pages[page].macro_boxes.iter().find_map(|b| {
        let key = b.children.iter().find(|(_, c)| c.kind == ChildKind::Symbol && c.item == id)?.0;
        let m = macro_boxes::macro_of(prj, b)?;
        // The bindings do not reach a further representation type.
        let bound = b.representation.is_empty() && m.bindings.iter().any(|x| x.child == *key && x.property.strip_prefix("input.") == Some(input));
        (bound || m.parameter_list().iter().any(|p| p.name == input)).then_some(b.name.as_str())
    })
}

/// The values given to a placed macro, its variant among them.
fn given(b: &MacroBox) -> Values {
    let mut given = b.values.clone();
    if !b.variant.is_empty() {
        given.entry(VARIANT.into()).or_insert_with(|| b.variant.clone());
    }
    given
}

/// The card with the values of the placed macro `b` of the macro `m`, none for one without values; `generation` is that of
/// the project. Gives the values to set (none: not given any more).
pub fn values_card(ui: &mut egui::Ui, prj: &Project, generation: u64, b: &MacroBox, m: &Macro) -> Option<BTreeMap<String, Option<String>>> {
    let looked = look(ui, prj, generation, b, m);
    if m.parameter_list().is_empty() && looked.placeholders.is_empty() {
        return None;
    }
    card(ui, |ui| {
        card_header(ui, tr("Macro"));
        ui.label(&b.name);
        if let Some(why) = &looked.stale {
            ui.colored_label(openecraft_ui::style::warning(), why);
            ui.disable();
        }
        value_rows(ui, b.id, m, &given(b), &looked.placeholders)
    })
}

/// The value sets, the parameters of `m` and `placeholders` of its drawing as fields, for the object `id` that has the
/// values `before`; gives the values to set (none: not given any more).
pub fn value_rows(ui: &mut egui::Ui, id: u64, m: &Macro, before: &Values, placeholders: &[String]) -> Option<BTreeMap<String, Option<String>>> {
    let completed = m.complete(before);
    let mut now = before.clone();
    if let Err(refused) = &completed {
        ui.colored_label(openecraft_ui::style::warning(), refused);
    }
    if !m.value_sets.is_empty() {
        ui.horizontal(|ui| {
            ui.label(tr("Value set"));
            if let Some(values) = set_menu(ui, egui::Id::unique(("macro_set", id)), m, before) {
                now = values;
            }
        });
    }
    egui::Grid::new(("macro_values", id)).num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
        for p in m.parameter_list() {
            ui.label(if p.name == VARIANT { tr("Variant") } else { &p.name });
            let own = before.get(&p.name).filter(|v| !v.trim().is_empty());
            let shown = completed.as_ref().ok().and_then(|c| c.values.get(&p.name)).or(own).or(p.default.as_ref());
            let mut field = p.input();
            // What is shown is in effect already, not a default that would come instead.
            field.default = None;
            field.values = choice::offered(m, &p);
            // A check box has no list: it is held where the other value has no combination.
            let held = p.kind == ParameterKind::Bool && !field.values.is_empty() && field.values.iter().all(|v| Some(v) == shown);
            ui.horizontal(|ui| {
                let field_id = egui::Id::unique(("macro_value", id, &p.name));
                let new = ui.add_enabled_ui(!held, |ui| value_field(ui, field_id, &field, shown.map(String::as_str))).inner;
                if let Some(value) = new {
                    now = choice::choose(m, &now, &p.name, value.as_deref());
                }
                if own.is_some() && icons::button(ui, Icon::Undo, tr("Back to the default")).clicked() {
                    now = choice::choose(m, &now, &p.name, None);
                }
            });
            ui.end_row();
        }
        for name in placeholders {
            ui.label(format!("{{{name}}}"));
            let field = SymbolInput { name: name.clone(), kind: InputKind::Text, default: None, values: Vec::new() };
            if let Some(value) = value_field(ui, egui::Id::unique(("macro_placeholder", id, name)), &field, before.get(name).map(String::as_str)) {
                now.extend(value.map(|value| (name.clone(), value)));
            }
            ui.end_row();
        }
        if let Some(part) = completed.as_ref().ok().map(|c| &c.part).filter(|part| !part.is_empty()) {
            ui.label(tr("Part"));
            ui.label(part);
            ui.end_row();
        }
    });
    let names: BTreeSet<&String> = before.keys().chain(now.keys()).collect();
    let set: BTreeMap<String, Option<String>> = names.into_iter().filter(|n| before.get(*n) != now.get(*n)).map(|n| (n.clone(), now.get(n).cloned())).collect();
    ui.add_space(6.0);
    (!set.is_empty()).then_some(set)
}

#[cfg(test)]
mod tests;
