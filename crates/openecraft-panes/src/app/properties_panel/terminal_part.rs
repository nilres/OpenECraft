//! The part of terminals on the Parts tab (#2413): for which terminals of the strip a part is chosen, and the part
//! they have.

use super::steps::{Edits, Step};
use super::{PartAsk, PropertiesState};
use openecraft_ui::icons::{self, Icon};
use crate::parts_ui::TerminalScope;
use egui::RichText;
use openecraft_core::model::Project;
use openecraft_core::strips::{self, own_parts};
use openecraft_core::symbols::Func;
use openecraft_i18n::{tr, tr_fmt};
use openecraft_ui::ui_kit;
use std::collections::BTreeSet;

/// The terminals among the symbols `ids` of page `page` and their strip, when the devices among those are one strip
/// with several terminals: only there a part can be for some of them.
pub fn terminals_of(prj: &Project, page: usize, ids: &BTreeSet<u64>) -> Option<(String, Vec<u64>)> {
    let found: Vec<_> = prj.pages.get(page)?.symbols.iter().filter(|s| ids.contains(&s.id) && !s.tag.is_empty()).collect();
    let strip = found.first()?.tag.clone();
    if !found.iter().all(|s| s.tag == strip && prj.symbol(&s.sym).is_some_and(|d| d.func == Func::Terminal)) || !strips::is_strip(prj, &strip) {
        return None;
    }
    let ids: Vec<u64> = found.iter().map(|s| s.id).collect();
    own_parts::blocks_of(prj, &strip, &ids).ok()?;
    (own_parts::blocks(prj, &strip).len() > 1).then_some((strip, ids))
}

/// The scope of a choice for the terminals `ids` of `strip`, with the name the part selection shows.
pub fn scope_of(prj: &Project, strip: &str, ids: Vec<u64>) -> TerminalScope {
    let chosen = own_parts::blocks_of(prj, strip, &ids).unwrap_or_default();
    let names: Vec<String> = own_parts::blocks(prj, strip).into_iter().filter(|b| chosen.contains(&b.id)).map(|b| b.name).collect();
    TerminalScope { name: format!("{strip}:{}", names.join(", ")), count: names.len(), ids: Some(ids) }
}

impl PropertiesState<'_> {
    /// The card of the part of the terminals `ids` of `strip`: the choice between them and the whole strip (them, until
    /// the user chooses otherwise), the part they have, and the buttons to choose one or go back to that of the strip.
    /// `held`: why they cannot be edited. Gives whether the whole strip is chosen.
    pub fn terminal_part_card(&mut self, ui: &mut egui::Ui, strip: &str, ids: &[u64], held: Option<&str>, out: &mut Edits) -> bool {
        let prj = &self.session.prj;
        let blocks = own_parts::blocks(prj, strip);
        let chosen = own_parts::blocks_of(prj, strip, ids).unwrap_or_default();
        let key = ui.scope_id().with(("terminal_part_scope", strip, ids));
        let mut whole = ui.data(|d| d.get_temp(key)).unwrap_or(false);
        let mut ask = None;
        ui_kit::card(ui, |ui| {
            ui_kit::card_header(ui, tr("Terminal part"));
            ui.horizontal_wrapped(|ui| {
                ui.label(tr("Applies to"));
                let these = if ids.len() == 1 { tr("This terminal").to_string() } else { tr_fmt!("Selected terminals ({})", ids.len()) };
                ui.radio_value(&mut whole, false, these);
                ui.radio_value(&mut whole, true, tr_fmt!("Whole strip ({} terminals)", blocks.len()));
            });
            let shown: Vec<_> = blocks.iter().filter(|b| whole || chosen.contains(&b.id)).collect();
            // Each part once, a terminal's own apart from that of the strip.
            let mut parts: Vec<(&str, &str, usize)> = Vec::new();
            for b in &shown {
                let from = if b.area { tr("part of the area") } else if b.own { tr("own part") } else { tr("part of the strip") };
                match parts.iter_mut().find(|(n, f, _)| *n == b.part && *f == from) {
                    Some(p) => p.2 += 1,
                    None => parts.push((&b.part, from, 1)),
                }
            }
            for (number, from, count) in parts {
                ui.horizontal_wrapped(|ui| {
                    if number.is_empty() {
                        ui.weak(tr("No part"));
                    } else if ui.link(RichText::new(number).monospace()).clicked() {
                        ask = Some(PartAsk::Show(number.to_string()));
                    }
                    if shown.len() > 1 {
                        ui.label(format!("× {count}"));
                    }
                    if !number.is_empty() {
                        ui.weak(from);
                    }
                });
            }
            ui.add_enabled_ui(held.is_none(), |ui| {
                ui.horizontal_wrapped(|ui| {
                    if icons::text_button(ui, Icon::ReplaceSymbol, tr("Choose part…")).on_hover_text(tr("Part selection from the parts database")).clicked() {
                        let scope = if whole { TerminalScope { ids: None, count: blocks.len(), name: strip.to_string() } } else { scope_of(prj, strip, ids.to_vec()) };
                        ask = Some(PartAsk::Terminals(strip.to_string(), scope));
                    }
                    if shown.iter().any(|b| b.own) && ui.button(tr("Back to the part of the strip")).on_hover_text(tr("Takes the parts of their own off these terminals")).clicked() {
                        out.steps.push(Step::StripPart { strip: strip.to_string(), ids: (!whole).then(|| ids.to_vec()) });
                    }
                });
            })
            .response
            .on_disabled_hover_text(held.unwrap_or_default());
            if !whole {
                ui.weak(tr("The other parts and the accessories are listed for the whole strip."));
            }
        });
        ui.data_mut(|d| d.insert_temp(key, whole));
        if ask.is_some() {
            self.asked.part = ask;
        }
        whole
    }
}
