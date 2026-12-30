//! The list *Representations* of a part of an EPLAN import in the Insert center: the variants of its macro by
//! their representation type, those that fit the open page first.

use super::*;
use openecraft_core::model::PageKind;
use openecraft_core::parts::eplan_variants::{self, Listed};
use openecraft_i18n::tr_const;
use serde_json::Value;

/// The preview in the list and the one while the pointer is over an entry.
const SMALL: egui::Vec2 = egui::vec2(96.0, 72.0);
const LARGE: egui::Vec2 = egui::vec2(360.0, 270.0);

/// The representation types of EPLAN's macros whose numbers are known (`Listed::function_type`).
const TYPES: [(u64, &str); 5] = [(1, tr_const!("Multi-line")), (2, tr_const!("Single-line")), (4, tr_const!("Overview")), (6, tr_const!("Panel layout")), (10, tr_const!("3D"))];

fn type_name(number: u64) -> String {
    TYPES.iter().find(|(n, _)| *n == number).map_or_else(|| tr_fmt!("Representation type {}", number), |(_, name)| tr(name).to_string())
}

/// The representation types that fit a page, the best first; a schematic starts with multi-line, the first number.
fn fitting(page: Option<PageKind>) -> &'static [u64] {
    match page {
        Some(PageKind::Overview) => &[4, 2],
        Some(PageKind::Mounting(_) | PageKind::Drilling(_)) => &[6],
        Some(PageKind::Model(_)) => &[10],
        _ => &[],
    }
}

/// The representations of `part`; the key of the one clicked.
pub(super) fn show(ui: &mut egui::Ui, session: &Session, part: &parts::Part) -> Option<String> {
    let first = fitting(session.prj.pages.get(session.page).map(|p| p.kind));
    let mut groups: BTreeMap<(usize, u64), Vec<(Listed<'_>, &Value)>> = BTreeMap::new();
    let mut unread = Vec::new();
    for (v, entry) in eplan_variants::list(part).into_iter().zip(&part.eplan_variants) {
        if entry["symbol"]["key"].is_string() {
            let number = v.function_type.unwrap_or_default();
            groups.entry((first.iter().position(|n| *n == number).unwrap_or(first.len()), number)).or_default().push((v, entry.as_ref()));
        } else {
            unread.push(v);
        }
    }
    let mut picked = None;
    for ((_, number), variants) in &groups {
        egui::CollapsingHeader::new(RichText::new(format!("{} ({})", type_name(*number), variants.len())).strong()).id_salt(("variants", &part.number, number)).default_open(true).show(ui, |ui| {
            for (v, entry) in variants {
                if ui.push_id(&v.key, |ui| variant_row(ui, &session.prj, v, entry)).inner {
                    picked = Some(v.key.to_string());
                }
            }
        });
    }
    if !unread.is_empty() {
        ui.horizontal(|ui| {
            notes(ui, |ui| {
                for v in &unread {
                    ui.label(v.error.unwrap_or(&v.key));
                }
            });
            ui.weak(tr_fmt!("Macros not read ({})", unread.len()));
        });
    }
    picked
}

/// A variant with its preview, named by its description, else by its letter; whether it was clicked.
fn variant_row(ui: &mut egui::Ui, prj: &Project, v: &Listed<'_>, entry: &Value) -> bool {
    let letter = tr_fmt!("Variant {}", macros::variant_letter(entry["variant_id"].as_u64().and_then(|n| n.try_into().ok()).unwrap_or_default()));
    let described = !v.description.trim().is_empty();
    let name = if described { v.description } else { &letter };
    let caption = v.plc_channel.map_or_else(|| name.to_string(), |channel| format!("{name} · {channel}"));
    let about = |r: egui::Response| {
        if !v.placeable {
            let why = tr("This representation has no drawing to place");
            return r.on_hover_text(why).on_disabled_hover_text(why);
        }
        r.on_hover_ui(|ui| {
            ui.label(&caption);
            ui.weak(v.name);
            symbol_icon(ui, prj, &v.key, LARGE);
        })
    };
    ui.horizontal(|ui| {
        let preview = about(symbol_icon(ui, prj, &v.key, SMALL));
        ui.vertical(|ui| {
            let button = about(ui.add_enabled(v.placeable, egui::Button::new(caption.as_str()).truncate()));
            ui.horizontal(|ui| {
                if described {
                    ui.weak(&letter);
                }
                if !v.warnings.is_empty() || !v.unresolved.is_empty() {
                    notes(ui, |ui| variant_notes(ui, prj, v));
                }
            });
            v.placeable && (preview.clicked() || button.clicked())
        })
        .inner
    })
    .inner
}

/// A small warning icon that shows the technical notes of the import when it is clicked.
fn notes(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui)) {
    let r = icons::button(ui, Icon::Warning, tr("Technical notes of the import"));
    egui::Popup::menu(&r).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| egui::ScrollArea::vertical().max_height(300.0).show(ui, content));
}

/// What the import could not map in a variant, with the reference artwork of unresolved placements.
fn variant_notes(ui: &mut egui::Ui, prj: &Project, v: &Listed<'_>) {
    for warning in &v.warnings {
        ui.label(*warning);
    }
    if v.unresolved.is_empty() {
        return;
    }
    ui.strong(tr_fmt!("Unresolved placements ({})", v.unresolved.len()));
    for r in v.unresolved {
        let text = |key: &str| r[key].as_str().unwrap_or_default();
        let designations = r["designations"].as_array().into_iter().flatten().filter_map(Value::as_str).collect::<Vec<_>>().join("; ");
        ui.horizontal(|ui| {
            if let Some((lib_id, _)) = text("master").rsplit_once('/') {
                let review = format!("user:pdf-review:{}", lib_id.replace('/', ":"));
                if prj.symbol(&review).is_some() {
                    symbol_icon(ui, prj, &review, egui::vec2(48.0, 32.0)).on_hover_text(tr("Reference artwork without pin anchors"));
                }
            }
            ui.label(format!("{}  {}  {}  {}", text("master"), text("object"), text("plug"), designations)).on_hover_text(text("reason"));
        });
    }
}

#[cfg(test)]
mod tests;
