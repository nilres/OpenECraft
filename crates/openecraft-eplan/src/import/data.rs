//! Data of the project as a whole: its properties, the structure of the plant, settings of cross references, cards of
//! controllers.

use super::drawing::date;
use super::{Import, LICENSE};
use openecraft_import::model::{LossKind, Structure};
use serde_json::{json, Map, Value};

/// Properties of the project that OpenECraft has a field for.
pub(crate) const FIELDS: [(u16, &str); 9] = [
    (10011, "description"),
    (10013, "number"),
    (10014, "order"),
    (10015, "company"),
    (10020, "creator"),
    (CREATED, "date"),
    (10032, "site"),
    (YEAR, "year"),
    (10370, "customer"),
];
pub(crate) const CREATED: u16 = 10021;
pub(crate) const YEAR: u16 = 10042;
/// Folders, login name, telephone and address of the one who made the project: nothing of the plan.
const PERSONAL: [i64; 7] = [10009, 10010, 10045, 10517, 10022, 3012, 3013];
/// Whether a property of the project says something about the license or the computer and not about the plan.
pub(crate) fn is_personal(id: i64) -> bool {
    id == LICENSE || PERSONAL.contains(&id)
}

/// Levels of structure identifiers with descriptions.
const ASPECTS: [(i64, &str); 4] = [(1100, "Function"), (1200, "Location"), (1300, "Assignment"), (1400, "Installation")];

impl Import<'_> {
    pub(super) fn data(&mut self) {
        self.properties();
        self.structures();
        self.cross_references();
        for (tag, card) in self.plc.cards() {
            let texts = [("description", card.text), ("slot", card.slot), ("station", card.station), ("device", card.device)];
            let texts: Map<String, Value> = texts.into_iter().filter(|t| !t.1.is_empty()).map(|(k, v)| (k.into(), v.into())).collect();
            self.out.plc_cards.insert(tag.into(), texts.into());
            if !card.cpu.is_empty() {
                self.find(LossKind::Note, "name of the CPU of a card, not taken over", format!("{tag}: {}", card.cpu));
            }
        }
    }

    fn properties(&mut self) {
        for (id, value) in &self.project.info {
            if id.parse().is_ok_and(is_personal) || value.is_empty() {
                continue;
            }
            self.out.info.insert(format!("eplan.{id}"), value.clone());
        }
        for (id, name) in FIELDS {
            let text = self.info(id);
            let text = if id == CREATED { date(&text) } else { text.trim().to_string() };
            if !text.is_empty() && (id != YEAR || text.bytes().all(|b| b.is_ascii_digit())) {
                self.out.info.insert(format!("project.{name}"), text);
            }
        }
    }

    /// The identifiers with a description, in the order of the project.
    fn structures(&mut self) {
        let mut found: Vec<_> = self.project.structures.iter().filter(|(_, s)| !s.description.trim().is_empty()).filter_map(|((level, id), s)| Some((ASPECTS.iter().position(|a| a.0 == *level)?, id, s))).collect();
        found.sort_by(|a, b| a.0.cmp(&b.0).then(a.2.rank.unwrap_or(f64::MAX).total_cmp(&b.2.rank.unwrap_or(f64::MAX))));
        self.out.structures = found.into_iter().map(|(aspect, id, s)| Structure { aspect: ASPECTS[aspect].1.into(), identifier: id.clone(), description: s.description.trim().into(), defined: true }).collect();
    }

    fn cross_references(&mut self) {
        let is_set = |name: &str| self.settings.get(&format!("EsCrossReference.{name}")).is_some_and(|v| v.trim() == "1");
        // Without a source the 1st and 2nd, 3rd and 4th interruption with the same name refer to each other.
        let mut out = json!({ "interruptions": "Pairs" });
        for (name, field) in [("SeparatorForPage", "prefix"), ("SeparatorBetweenPageAndPath", "separator")] {
            if let Some(sign) = self.settings.get(&format!("EsCrossReference.Format.{name}")) {
                out[field] = sign.as_str().into();
            }
        }
        if is_set("Function.ShowJustOneCrossReferencePerPlacementType") {
            out["first_only"] = true.into();
        }
        let whole = is_set("Function.ShowFullStructure");
        if whole {
            out["structure"] = "Always".into();
        }
        let other = whole != is_set("Interruptionpoint.ShowFullStructure");
        let in_brackets = is_set("Format.ShowInBrackets");
        self.out.xref = out;
        for (wanted, text) in [(other, "cross references of interruptions show the structure in another way than those of functions"), (in_brackets, "cross references in brackets, shown without")] {
            if wanted {
                self.find(LossKind::Different, text, String::new());
            }
        }
    }
}
