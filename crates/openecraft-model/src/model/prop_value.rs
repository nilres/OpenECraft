//! Typed value of a property, read from and written to the stored text.

use super::properties::{DataType, PropDef};
use crate::units::UnitGroup;

#[derive(Clone, Debug, PartialEq)]
pub enum PropValue {
    None,
    /// Text, multi-line text, multilingual text (kept as written), selection and link.
    Text(String),
    Int(i64),
    Real(f64),
    Bool(bool),
    /// `YYYY-MM-DD`.
    Date(String),
    /// `YYYY-MM-DDTHH:MM`.
    DateTime(String),
    /// A number in the SI base unit of its group.
    Quantity { si: f64, group: UnitGroup },
}

impl PropValue {
    /// The stored text: what `properties::set` accepts again.
    pub fn to_text(&self) -> String {
        match self {
            PropValue::None => String::new(),
            PropValue::Text(s) | PropValue::Date(s) | PropValue::DateTime(s) => s.clone(),
            PropValue::Int(n) => n.to_string(),
            PropValue::Real(x) => x.to_string(),
            PropValue::Bool(b) => b.to_string(),
            PropValue::Quantity { si, group } => format!("{} {}", number_text(*si), group.base().symbol),
        }
    }

    /// A quantity as text in a unit of its group ("5.5 kW"); `None` for other values or units.
    pub fn display_in(&self, unit: &str) -> Option<String> {
        let PropValue::Quantity { si, group } = self else { return None };
        let unit = group.unit(unit)?;
        Some(unit.written(&shown(unit.from_si(*si))))
    }

    /// The number of a value that has one, in SI for a quantity.
    pub fn number(&self) -> Option<f64> {
        match self {
            PropValue::Int(n) => Some(*n as f64),
            PropValue::Real(x) | PropValue::Quantity { si: x, .. } => Some(*x),
            _ => None,
        }
    }
}

/// A number without trailing zeros ("5500", "0.5"); rounded to 12 significant digits against float noise.
pub fn number_text(x: f64) -> String {
    format!("{x:.11e}").parse::<f64>().unwrap_or(x).to_string()
}

/// `YYYY-MM-DD`.
pub(crate) fn date(v: &str) -> Option<String> {
    let parts: Vec<&str> = v.split('-').collect();
    let ok = parts.len() == 3 && parts[0].len() == 4 && parts.iter().all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()));
    ok.then(|| v.to_string())
}

/// `YYYY-MM-DD HH:MM` or `YYYY-MM-DDTHH:MM`, as `YYYY-MM-DDTHH:MM`.
pub(crate) fn date_time(v: &str) -> Option<String> {
    let (date, time) = v.split_once(['T', ' '])?;
    let nums = |s: &str, n: usize| s.len() == n && s.bytes().all(|b| b.is_ascii_digit());
    let d: Vec<&str> = date.split('-').collect();
    let t: Vec<&str> = time.trim().split(':').collect();
    let ok = d.len() == 3 && nums(d[0], 4) && nums(d[1], 2) && nums(d[2], 2) && t.len() == 2 && nums(t[0], 2) && nums(t[1], 2);
    ok.then(|| format!("{date}T{}", time.trim()))
}

impl PropDef {
    /// The typed value of stored text (a quantity is stored in SI); text that does not
    /// fit the type stays `Text`, so that old files are shown as they are.
    pub fn parse_value(&self, text: &str) -> PropValue {
        if text.is_empty() {
            return PropValue::None;
        }
        let as_text = || PropValue::Text(text.to_string());
        match self.ty {
            DataType::Integer => text.parse().map_or_else(|_| as_text(), PropValue::Int),
            DataType::Real => text.replace(',', ".").parse().map_or_else(|_| as_text(), PropValue::Real),
            DataType::Bool => match text {
                "true" => PropValue::Bool(true),
                "false" => PropValue::Bool(false),
                _ => as_text(),
            },
            DataType::Date => date(text).map_or_else(as_text, PropValue::Date),
            DataType::DateTime => date_time(text).map_or_else(as_text, PropValue::DateTime),
            DataType::Quantity => match (self.unit_group(), text.parse()) {
                (Some(group), Ok(si)) => PropValue::Quantity { si, group },
                _ => as_text(),
            },
            _ => as_text(),
        }
    }
}

impl PropDef {
    /// The unit of a quantity a view shows: `unit` when the group has it, else the
    /// display unit of the definition, else the base unit of the group.
    pub fn view_unit(&self, unit: &str) -> Option<&'static crate::units::Unit> {
        let group = self.unit_group()?;
        group.unit(unit.trim()).or_else(|| group.unit(&self.unit)).or(Some(group.base()))
    }

    /// Stored text shown in a unit ("5.5 kW"); other types as `format` does.
    pub fn format_in(&self, stored: &str, unit: &str) -> String {
        match (self.ty, self.view_unit(unit), self.parse_value(stored)) {
            (DataType::Quantity, Some(u), PropValue::Quantity { si, .. }) => u.written(&shown(u.from_si(si))),
            _ => self.format(stored),
        }
    }

    /// What a value editor puts in its text field: the number of a quantity in `unit`
    /// (the unit stands beside the field), other values as stored.
    pub fn edit_text(&self, stored: &str, unit: &str) -> String {
        match (self.ty, self.view_unit(unit), self.parse_value(stored)) {
            (DataType::Quantity, Some(u), PropValue::Quantity { si, .. }) => {
                let number = shown(u.from_si(si));
                // A number the unit writes another way (2/0 AWG) is edited as it is written.
                Some(u.written(&number)).filter(|w| !w.starts_with(&number)).unwrap_or(number)
            }
            _ => stored.to_string(),
        }
    }

    /// Text typed into a value editor, ready for `properties::set`: a quantity typed as
    /// a bare number is read in `unit`; with a unit of its own ("5.5 kW") it stays.
    pub fn entry_text(&self, input: &str, unit: &str) -> String {
        let t = input.trim();
        match self.view_unit(unit) {
            Some(u) if self.ty == DataType::Quantity && !t.is_empty() && t.chars().all(|c| c.is_ascii_digit() || "+-.,".contains(c)) => format!("{t} {}", u.symbol),
            _ => input.to_string(),
        }
    }
}

/// A number for display: 6 decimals at most.
pub(crate) fn shown(x: f64) -> String {
    ((x * 1e6).round() / 1e6).to_string()
}
