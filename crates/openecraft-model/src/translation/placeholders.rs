//! Which entry of a dictionary translates a line: the entry of the line itself, else one with placeholders. `%0` to
//! `%99` each stand for one whole run of the digits 0 to 9, so `Motor %0` fits "Motor 1" and "Motor 040" and a decimal
//! number takes two (`%0.%1kw`). The same placeholder twice stands for the same digits. Every lookup in the project's
//! and the system dictionary goes through [`find`]; the texts that are not translated are matched by [`entries`] too.

use super::Dictionary;
use openecraft_i18n::tr_fmt;
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Bound;

enum Piece<'a> {
    Text(&'a str),
    Number(u8),
}

/// The run of digits `text` begins with.
fn digits(text: &str) -> &str {
    &text[..text.len() - text.trim_start_matches(|c: char| c.is_ascii_digit()).len()]
}

/// The text and the placeholders of an entry or a translation. Any other percent sign is text: `50 %`, `%05`, `%100`.
fn pieces(text: &str) -> Vec<Piece<'_>> {
    let mut out = Vec::new();
    let mut from = 0;
    for (at, _) in text.match_indices('%') {
        let run = digits(&text[at + 1..]);
        match run.parse::<u8>() {
            Ok(n) if n < 100 && n.to_string() == run => {
                out.extend([Piece::Text(&text[from..at]), Piece::Number(n)]);
                from = at + 1 + run.len();
            }
            _ => {}
        }
    }
    out.push(Piece::Text(&text[from..]));
    out
}

fn numbers(text: &str) -> BTreeSet<u8> {
    pieces(text).into_iter().filter_map(|p| if let Piece::Number(n) = p { Some(n) } else { None }).collect()
}

/// Whether `text` has a placeholder.
pub fn has(text: &str) -> bool {
    !numbers(text).is_empty()
}

/// The entry that fits `line` and every text that differs from it only in its numbers: each run of digits as a
/// placeholder of its own. None for a line without digits or with more runs than there are placeholders.
pub fn form(line: &str) -> Option<String> {
    let (mut out, mut rest, mut n) = (String::new(), line, 0);
    while let Some(at) = rest.find(|c: char| c.is_ascii_digit()) {
        out += &format!("{}%{n}", &rest[..at]);
        rest = &rest[at + digits(&rest[at..]).len()..];
        n += 1;
    }
    (1..=100).contains(&n).then(|| out + rest)
}

/// Whether `translation` has every placeholder of `line`: a machine that lost one would lose the number in every text.
pub fn keeps_all(line: &str, translation: &str) -> bool {
    numbers(line).is_subset(&numbers(translation))
}

/// Refuses a translation that names a placeholder `line` does not have.
pub fn check(line: &str, translation: &str) -> Result<(), String> {
    match numbers(translation).difference(&numbers(line)).next() {
        Some(n) => Err(tr_fmt!("The translation \"{}\" names the placeholder {}, which \"{}\" does not have", translation.trim(), format!("%{n}"), line.trim())),
        None => Ok(()),
    }
}

/// [`check`] for the translations of `after` that `before` does not have: a dictionary of an earlier version keeps
/// its texts.
pub fn check_new(before: &Dictionary, after: &Dictionary) -> Result<(), String> {
    after
        .iter()
        .flat_map(|(line, tr)| tr.iter().map(move |(lang, t)| (line, lang, t)))
        .filter(|(line, lang, t)| before.get(*line).and_then(|tr| tr.get(*lang)) != Some(*t))
        .try_for_each(|(line, _, t)| check(line, t))
}

/// An entry with placeholders that fits a line, with the digits each of them stands for.
struct Fit<'d, 'l, V> {
    entry: &'d str,
    value: &'d V,
    digits: BTreeMap<u8, &'l str>,
    /// How many runs of digits of the line are left to placeholders.
    runs: usize,
}

fn fit<'d, 'l, V>(entry: &'d str, value: &'d V, line: &'l str) -> Option<Fit<'d, 'l, V>> {
    let mut out = Fit { entry, value, digits: BTreeMap::new(), runs: 0 };
    let mut rest = line;
    for piece in pieces(entry) {
        match piece {
            Piece::Text(t) => rest = rest.strip_prefix(t)?,
            Piece::Number(n) => {
                let run = digits(rest);
                let whole = !line[..line.len() - rest.len()].ends_with(|c: char| c.is_ascii_digit());
                if run.is_empty() || !whole || *out.digits.entry(n).or_insert(run) != run {
                    return None;
                }
                rest = &rest[run.len()..];
                out.runs += 1;
            }
        }
    }
    (rest.is_empty() && out.runs > 0).then_some(out)
}

/// The beginnings of entries that are `head` and one more digit.
fn with_a_digit<V>(dict: &BTreeMap<String, V>, head: &str) -> Vec<String> {
    let mut out = Vec::new();
    for c in '0'..='9' {
        let next = format!("{head}{c}");
        match first(dict, &next) {
            Some(k) if k.starts_with(&next) => out.push(next),
            Some(k) if k.starts_with(head) => {}
            _ => break,
        }
    }
    out
}

/// The first entry at or after `from` in the order of the dictionary.
fn first<'d, V>(dict: &'d BTreeMap<String, V>, from: &str) -> Option<&'d str> {
    dict.range::<str, _>((Bound::Included(from), Bound::Unbounded)).next().map(|(k, _)| k.as_str())
}

/// The entries with placeholders that fit `line`, the best first: the one that leaves the fewest runs of digits to
/// placeholders, then the one with the fewest different placeholders, then the first of the dictionary. A line without
/// letters is not translated and has none. The sorted entries are searched run by run, only as far as one begins like
/// the line, so a line takes a few probes and not a pass over the dictionary.
fn fitting<'d, 'l, V>(dict: &'d BTreeMap<String, V>, line: &'l str) -> Vec<Fit<'d, 'l, V>> {
    let mut out = Vec::new();
    if !line.chars().any(char::is_alphabetic) {
        return out;
    }
    let mut open = vec![(String::new(), line)];
    while let Some((mut head, rest)) = open.pop() {
        let Some(at) = rest.find(|c: char| c.is_ascii_digit()) else {
            head.push_str(rest);
            out.extend(dict.get_key_value(&head).and_then(|(entry, value)| fit(entry, value, line)));
            continue;
        };
        let run = digits(&rest[at..]);
        let rest = {
            head.push_str(&rest[..at]);
            &rest[at + run.len()..]
        };
        let kept = format!("{head}{run}");
        if first(dict, &kept).is_some_and(|k| k.starts_with(&kept)) {
            open.push((kept, rest));
        }
        head.push('%');
        for one in with_a_digit(dict, &head) {
            open.extend(with_a_digit(dict, &one).into_iter().map(|two| (two, rest)));
            open.push((one, rest));
        }
    }
    out.sort_by_key(|f| (f.runs, f.digits.len(), f.entry));
    out
}

/// The entries of `dict` that fit `line`: its own and those with placeholders.
pub fn entries<'d, V>(dict: &'d BTreeMap<String, V>, line: &str) -> Vec<&'d str> {
    let own = dict.get_key_value(line).map(|(k, _)| k.as_str());
    own.into_iter().chain(fitting(dict, line).into_iter().map(|f| f.entry)).collect()
}

/// The translation of a line a dictionary has.
pub struct Found<'d> {
    /// The entry it comes from, the line itself or one with placeholders.
    pub entry: &'d str,
    /// The translation as the entry has it.
    pub translation: &'d str,
    /// The translation of the line, with its digits in the place of the placeholders.
    pub text: Cow<'d, str>,
}

/// The translation of `line`: that of its own entry, word for word, else of the best entry with placeholders that
/// `pick` takes one from. A translation that names a placeholder its entry does not have is no translation of a line
/// with digits.
pub fn find<'d>(dict: &'d Dictionary, line: &str, pick: impl Fn(&str, &'d BTreeMap<String, String>) -> Option<&'d str>) -> Option<Found<'d>> {
    let line = line.trim();
    if let Some((entry, translation)) = dict.get_key_value(line).and_then(|(k, tr)| Some((k, pick(k, tr)?))) {
        return Some(Found { entry, translation, text: Cow::Borrowed(translation) });
    }
    fitting(dict, line).into_iter().find_map(|f| {
        let translation = pick(f.entry, f.value)?;
        let text: Option<String> = pieces(translation)
            .into_iter()
            .map(|p| match p {
                Piece::Text(t) => Some(t),
                Piece::Number(n) => f.digits.get(&n).copied(),
            })
            .collect();
        Some(Found { entry: f.entry, translation, text: Cow::Owned(text?) })
    })
}

#[cfg(test)]
mod tests;
