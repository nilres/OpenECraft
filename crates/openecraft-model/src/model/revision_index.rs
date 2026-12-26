//! Numbering schemes of the revision index (roadmap F19.4): a library item
//! (`revision_index_scheme`) keyed by its name and chosen by the project by its library ID
//! (`revision_marking.index_scheme`), so that a rename keeps the choice. A scheme is a row of
//! elements, separators (fixed text) and one counter, numeric or counting through characters the
//! user gives like spreadsheet columns (with A, K and S: A, K, S, AA, AK, AS, KA, ...), with a
//! minimum width and a filler. The index of every revision is the counter's value of a number,
//! the next one the value after the last revision's; a typed index that reads as another value
//! continues the count from there. A project that chooses no scheme counts as before
//! (`openecraft_core::revision`: A → B, Z → AA, 01 → 02).

use super::extra::Extra;
use super::Project;
use openecraft_i18n::tr;
use serde::{Deserialize, Serialize};

/// The library kind of the numbering schemes of the revision index.
pub const KIND: &str = "revision_index_scheme";

/// An element of a scheme.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Element {
    /// Fixed text: blanks, letters, digits or other characters.
    Separator {
        #[serde(default)]
        text: String,
    },
    /// The counter.
    Counter {
        /// The characters of an alphanumeric counter in their order; empty: a numeric counter.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        characters: String,
        /// The fewest characters of a value; 0: as many as the value needs.
        #[serde(default, skip_serializing_if = "is_zero")]
        width: u32,
        /// The character that fills a shorter value on the left up to the width; only with a width.
        /// Empty: `0` for a numeric counter.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        filler: String,
    },
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// A numbering scheme of the revision index.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct IndexScheme {
    pub name: String,
    pub elements: Vec<Element>,
    #[serde(flatten, skip_serializing_if = "Extra::is_empty")]
    pub extra: Extra,
}

/// The counter of a scheme, as its element holds it.
struct Counter {
    characters: Vec<char>,
    width: usize,
    filler: Option<char>,
    numeric: bool,
}

impl Counter {
    fn of(characters: &str, width: u32, filler: &str) -> Counter {
        let numeric = characters.is_empty();
        let filler = filler.chars().next().or(if numeric { Some('0') } else { None });
        Counter { characters: characters.chars().collect(), width: width as usize, filler, numeric }
    }

    /// The value of the number `n`: the number itself for a numeric counter, from 1 on through the
    /// characters (A, ..., S, AA, ...) for an alphanumeric one; filled up to the width.
    fn show(&self, n: u64) -> String {
        let mut text = if self.numeric {
            n.to_string()
        } else {
            let k = self.characters.len() as u64;
            let mut out = Vec::new();
            let mut n = n;
            while n > 0 && k > 0 {
                n -= 1;
                out.push(self.characters[(n % k) as usize]);
                n /= k;
            }
            out.into_iter().rev().collect()
        };
        let len = text.chars().count();
        if let (Some(filler), true) = (self.filler, self.width > len) {
            text = std::iter::repeat_n(filler, self.width - len).chain(text.chars()).collect();
        }
        text
    }

    /// The number whose value is exactly `text`.
    fn read(&self, text: &str) -> Option<u64> {
        let core = match self.filler {
            Some(filler) => text.trim_start_matches(filler),
            None => text,
        };
        let n = if self.numeric {
            match core {
                "" if !text.is_empty() => 0,
                core if core.chars().all(|c| c.is_ascii_digit()) => core.parse().ok()?,
                _ => return None,
            }
        } else {
            let k = self.characters.len() as u64;
            if core.is_empty() {
                return None;
            }
            core.chars().try_fold(0u64, |n, c| {
                let at = self.characters.iter().position(|x| *x == c)? as u64;
                n.checked_mul(k)?.checked_add(at + 1)
            })?
        };
        (self.show(n) == text).then_some(n)
    }
}

impl IndexScheme {
    /// The counter and the fixed texts before and after it; none without exactly one counter.
    fn parts(&self) -> Option<(String, Counter, String)> {
        let (mut before, mut after, mut counter) = (String::new(), String::new(), None);
        for element in &self.elements {
            match element {
                Element::Separator { text } if counter.is_none() => before.push_str(text),
                Element::Separator { text } => after.push_str(text),
                Element::Counter { .. } if counter.is_some() => return None,
                Element::Counter { characters, width, filler } => counter = Some(Counter::of(characters, *width, filler)),
            }
        }
        counter.map(|counter| (before, counter, after))
    }

    /// Why the scheme cannot number revisions; none when it can.
    pub fn check(&self) -> Result<(), String> {
        let counters = self.elements.iter().filter(|e| matches!(e, Element::Counter { .. })).count();
        if counters != 1 {
            return Err(tr("A numbering scheme of the revision index needs exactly one counter").to_string());
        }
        for element in &self.elements {
            let Element::Counter { characters, width, filler } = element else { continue };
            let mut seen = Vec::new();
            for c in characters.chars() {
                if !c.is_alphanumeric() || seen.contains(&c) {
                    return Err(tr("The characters of a counter can only be letters and digits, each once").to_string());
                }
                seen.push(c);
            }
            if filler.chars().count() > 1 {
                return Err(tr("The filler of a counter is one character").to_string());
            }
            if let Some(f) = filler.chars().next() {
                if *width == 0 {
                    return Err(tr("A filler needs a minimum width").to_string());
                }
                let taken = if characters.is_empty() { f.is_ascii_digit() && f != '0' } else { seen.contains(&f) };
                if taken {
                    return Err(tr("The filler cannot be a character the counter counts with").to_string());
                }
            }
        }
        Ok(())
    }

    /// The index of the number `n` (the first index is that of 1).
    pub fn index(&self, n: u64) -> String {
        match self.parts() {
            Some((before, counter, after)) => format!("{before}{}{after}", counter.show(n)),
            None => String::new(),
        }
    }

    /// The number whose index is exactly `text`; none for an index the scheme does not write.
    pub fn number(&self, text: &str) -> Option<u64> {
        let (before, counter, after) = self.parts()?;
        let middle = text.strip_prefix(before.as_str())?.strip_suffix(after.as_str())?;
        counter.read(middle)
    }

    /// The first index of the scheme.
    pub fn first(&self) -> String {
        self.index(1)
    }

    /// The index after `last`; none when the scheme does not write `last`.
    pub fn after(&self, last: &str) -> Option<String> {
        self.number(last.trim()).and_then(|n| n.checked_add(1)).map(|n| self.index(n))
    }

    /// The first `count` indexes, as a preview of the scheme.
    pub fn preview(&self, count: usize) -> Vec<String> {
        (1..=count as u64).map(|n| self.index(n)).collect()
    }
}

impl Project {
    /// The stored numbering scheme of the revision index with the library ID `id`.
    pub fn revision_index_scheme_by_id(&self, id: &str) -> Option<&IndexScheme> {
        let name = self.key_of_id(KIND, id)?;
        self.library_revision_index_scheme(&name)
    }

    /// The item `name` of the kind, from the standard it resolves from.
    pub fn library_revision_index_scheme(&self, name: &str) -> Option<&IndexScheme> {
        self.resolve_with(KIND, name, |s| s.revision_index_scheme.iter().find(|x| !x.name.is_empty() && x.name == name))
    }

    /// The numbering scheme of the revision index the project uses; none (none chosen, one it no
    /// longer has or one that cannot number) for the built-in counting.
    pub fn revision_index_scheme(&self) -> Option<&IndexScheme> {
        self.revision_index_scheme_by_id(&self.revision_marking.index_scheme).filter(|s| s.check().is_ok())
    }

    /// Chooses the numbering scheme of the revision index with the library ID `id`; empty: the
    /// built-in counting. An ID no scheme of the project has is refused.
    pub fn choose_revision_index_scheme(&mut self, id: &str) -> Result<(), String> {
        if !id.is_empty() && self.revision_index_scheme_by_id(id).is_none() {
            return Err(openecraft_i18n::tr_fmt!("No numbering scheme of the revision index with the ID {}", id));
        }
        self.revision_marking.index_scheme = id.to_string();
        Ok(())
    }
}

#[cfg(test)]
mod tests;
