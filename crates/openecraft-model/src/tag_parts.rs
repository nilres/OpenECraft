//! A device tag as its parts, for a form with a field for each (roadmap F04.6): the structure
//! identifiers and, for the device and every device above it (`-U1-K1`), the digits before the
//! letters, the letters, the counter and the subcounter (`=A1+CAB1-2K15.1`: `2`, `K`, `15`, `1`).

use crate::structure::notation::Notation;
use crate::structure::{check_identifier_in, Aspect, Dt};
use openecraft_i18n::{tr, tr_fmt};

/// The parts of one device of a tag.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Level {
    /// The digits before the letters.
    pub digits: String,
    pub letters: String,
    pub counter: String,
    /// What follows the first `.`, with further ones.
    pub subcounter: String,
}

impl Level {
    /// The parts of `2K15.1`. A device of digits only (`12.3`) has a counter and no letters.
    pub fn parse(device: &str) -> Level {
        let split = |s: &str, end: fn(char) -> bool| s.split_at(s.find(end).unwrap_or(s.len())).0.len();
        let (digits, rest) = device.split_at(split(device, |c| !c.is_ascii_digit()));
        let (letters, count) = rest.split_at(split(rest, |c| c.is_ascii_digit() || c == '.'));
        let (counter, subcounter) = count.split_once('.').unwrap_or((count, ""));
        let part = |s: &str| s.to_string();
        if letters.is_empty() {
            return Level { counter: part(digits), subcounter: part(subcounter), ..Level::default() };
        }
        Level { digits: part(digits), letters: part(letters), counter: part(counter), subcounter: part(subcounter) }
    }

    pub fn is_empty(&self) -> bool {
        *self == Level::default()
    }

    pub fn text(&self) -> String {
        let sub = if self.subcounter.is_empty() { String::new() } else { format!(".{}", self.subcounter) };
        format!("{}{}{}{sub}", self.digits, self.letters, self.counter)
    }

    /// The text, or why the parts make none that reads back as the same parts.
    fn checked(&self) -> Result<String, String> {
        if self.letters.is_empty() && !self.digits.is_empty() {
            return Err(tr("Digits before the letters need letters after them").to_string());
        }
        let text = self.text();
        if Level::parse(&text) != *self {
            return Err(tr_fmt!("{}: a part has characters of another one: digits before the letters, letters without digits, a counter that starts with a digit", text));
        }
        Ok(text)
    }
}

/// The parts of a tag.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TagForm {
    /// The structure identifiers; its product and name stay empty, [`TagForm::levels`] has them.
    pub structure: Dt,
    /// The devices from the outermost to the device itself, the last one; never empty.
    pub levels: Vec<Level>,
}

/// The aspects with a field of their own: all but the product, which the levels hold.
pub fn aspects() -> impl Iterator<Item = Aspect> {
    Aspect::ALL.into_iter().filter(|a| *a != Aspect::Product)
}

impl TagForm {
    pub fn of(tag: &str) -> TagForm {
        let mut structure = Dt::parse(tag);
        let (product, name) = (std::mem::take(&mut structure.product), std::mem::take(&mut structure.name));
        let above = product.split('-').filter(|d| !d.is_empty()).map(Level::parse);
        let levels = above.chain([Level::parse(name.trim_start_matches('-'))]).collect();
        TagForm { structure, levels }
    }

    /// The device itself.
    pub fn device_mut(&mut self) -> &mut Level {
        if self.levels.is_empty() {
            self.levels.push(Level::default());
        }
        self.levels.last_mut().expect("just added")
    }

    /// The tag of the parts, or what is wrong with them. A device above without any part is left out.
    pub fn tag(&self, notation: &Notation) -> Result<String, String> {
        let mut dt = Dt::default();
        for a in aspects() {
            *dt.get_mut(a) = check_identifier_in(notation, a, self.structure.get(a))?;
        }
        let Some((device, above)) = self.levels.split_last().filter(|(device, _)| !device.is_empty()) else {
            return Err(tr("The tag needs letters or a counter").to_string());
        };
        let above: Vec<String> = above.iter().filter(|l| !l.is_empty()).map(Level::checked).collect::<Result<_, _>>()?;
        dt.product = check_identifier_in(notation, Aspect::Product, &above.join("-"))?;
        // The signs of a tag are refused in the device as in an identifier.
        dt.name = format!("-{}", check_identifier_in(notation, Aspect::Location, &device.checked()?)?);
        Ok(dt.tag())
    }
}

#[cfg(test)]
mod tests;
