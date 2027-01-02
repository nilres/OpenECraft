//! Texts in further languages, for the dictionary of the project.

use super::*;
use crate::graphics::lines;
use serde_json::{json, Value as Json};

/// A line of text by its translations, each with how often it is there.
type Lines = BTreeMap<String, BTreeMap<String, Vec<(String, usize)>>>;

impl Reader<'_> {
    /// The project translates line by line from one language, here German. A text without a German version, or whose
    /// lines do not match, is counted.
    pub(super) fn languages(&mut self) -> Result<(), String> {
        let mut texts: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
        for (table, element) in [("String", None), ("StringArray", Some("StringID"))] {
            for r in rows(&self.table(table)?) {
                let element = element.map_or("None".into(), |e| r.text(e));
                texts.entry(format!("({}, {}, {element})", r.text("ID"), r.text("Type"))).or_default().push((r.text("Language").to_uppercase(), r.text("Text")));
            }
        }
        let mut dictionary = Lines::new();
        let mut left = 0;
        for versions in texts.values() {
            let (own, text) = versions.iter().find(|v| v.0 == "DE").unwrap_or(&versions[0]);
            // The last version of a language is the one that counts.
            let mut others: Vec<(&str, &str)> = Vec::new();
            for (l, t) in versions.iter().filter(|(l, t)| l != own && !t.trim().is_empty() && squeeze(t) != squeeze(text)) {
                match others.iter_mut().find(|o| o.0 == l) {
                    Some(o) => o.1 = t,
                    None => others.push((l, t)),
                }
            }
            for (l, t) in others {
                let code = l.to_lowercase();
                let (from, to) = (lines(text), lines(t));
                let (from, to): (Vec<&str>, Vec<&str>) = (from.split('\n').map(str::trim).collect(), to.split('\n').map(str::trim).collect());
                if own != "DE" || code.len() != 2 || !code.bytes().all(|c| c.is_ascii_lowercase()) || from.len() != to.len() {
                    left += 1;
                    continue;
                }
                for (a, b) in from.into_iter().zip(to).filter(|(a, b)| !a.is_empty() && !b.is_empty() && a != b && a.chars().any(char::is_alphabetic)) {
                    let known = dictionary.entry(a.to_owned()).or_default().entry(code.clone()).or_default();
                    match known.iter_mut().find(|k| k.0 == b) {
                        Some(k) => k.1 += 1,
                        None => known.push((b.to_owned(), 1)),
                    }
                }
            }
        }
        if left > 0 {
            self.find("text in another language not in the dictionary", left.to_string());
        }
        if dictionary.is_empty() {
            return Ok(());
        }
        let codes: BTreeSet<&String> = dictionary.values().flat_map(|t| t.keys()).collect();
        let best = |known: &[(String, usize)]| known.iter().reduce(|a, b| if b.1 > a.1 { b } else { a }).map(|k| Json::from(k.0.clone()));
        let shown: BTreeMap<&String, BTreeMap<&String, Option<Json>>> = dictionary.iter().map(|(line, t)| (line, t.iter().map(|(code, known)| (code, best(known))).collect())).collect();
        self.p.languages = json!({ "source": "de", "targets": codes, "dictionary": shown });
        Ok(())
    }
}
