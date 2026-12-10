//! Structured item numbers of library items (roadmap 3.7, `docs/architecture/ids-and-names.md`):
//! segments joined by dots, such as `1.10.20.10.2.0.1.A`. Numbers sort segment by segment,
//! as numbers where both segments are digits, and digits before text, so `1.20.9` comes
//! before `1.20.10` and `1.n` after `1.2`; text segments in natural order, like the macro
//! library (`Motor 2 kW` before `Motor 10 kW`).

use std::cmp::Ordering;
use std::fmt;

/// An item number: one or more segments, none empty.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ItemNumber(Vec<String>);

impl ItemNumber {
    /// A number from its text; `None` for an empty text or an empty segment (`1..2`).
    pub fn parse(text: &str) -> Option<ItemNumber> {
        Self::from_segments(text.trim().split('.'))
    }

    /// A number whose segments after the first `n` are one segment, dots and all: the part
    /// number of a part (`10.20.30.SIE.3RT2016-1AP01`).
    pub fn parse_with_rest(text: &str, n: usize) -> Option<ItemNumber> {
        Self::from_segments(text.trim().splitn(n + 1, '.'))
    }

    /// A number from its segments; `None` when there is none or one is empty.
    pub fn from_segments<S: Into<String>>(segments: impl IntoIterator<Item = S>) -> Option<ItemNumber> {
        let segments: Vec<String> = segments.into_iter().map(Into::into).collect();
        (!segments.is_empty() && segments.iter().all(|s| !s.is_empty())).then_some(ItemNumber(segments))
    }

    pub fn segments(&self) -> &[String] {
        &self.0
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Never true: a number has a segment at least.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The first `depth` segments (all of them when the number is shorter).
    pub fn prefix(&self, depth: usize) -> ItemNumber {
        ItemNumber(self.0[..depth.clamp(1, self.0.len())].to_vec())
    }

    /// The number without its last segment; `None` for a number of one segment.
    pub fn parent(&self) -> Option<ItemNumber> {
        (self.0.len() > 1).then(|| ItemNumber(self.0[..self.0.len() - 1].to_vec()))
    }

    /// Whether `prefix` is this number or its first segments.
    pub fn starts_with(&self, prefix: &ItemNumber) -> bool {
        self.0.starts_with(&prefix.0)
    }

    /// The number with `segment` appended.
    pub fn child(&self, segment: impl Into<String>) -> ItemNumber {
        let mut segments = self.0.clone();
        segments.push(segment.into());
        ItemNumber(segments)
    }

    /// The next free number below this one in steps of `step`: one step above the highest
    /// numeric last segment of the direct children among `taken`.
    pub fn next_child<'a>(&self, step: u64, taken: impl IntoIterator<Item = &'a ItemNumber>) -> ItemNumber {
        let step = step.max(1);
        let high = taken
            .into_iter()
            .filter(|n| n.parent().as_ref() == Some(self))
            .filter_map(|n| n.0.last().and_then(|s| s.parse::<u64>().ok()))
            .max();
        self.child(high.map_or(step, |h| (h / step + 1) * step).to_string())
    }
}

impl fmt::Display for ItemNumber {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0.join("."))
    }
}

/// Two segments: as numbers when both are digits, digits before text, text in natural order
/// (the numbers in it by value, `openecraft_parts::natural_cmp`), then by its characters.
pub fn compare_segments(a: &str, b: &str) -> Ordering {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit());
    match (digits(a), digits(b)) {
        (true, true) => {
            let (x, y) = (a.trim_start_matches('0'), b.trim_start_matches('0'));
            x.len().cmp(&y.len()).then_with(|| x.cmp(y)).then_with(|| a.cmp(b))
        }
        (true, false) => Ordering::Less,
        (false, true) => Ordering::Greater,
        (false, false) => openecraft_parts::natural_cmp(a, b).then_with(|| a.cmp(b)),
    }
}

impl Ord for ItemNumber {
    fn cmp(&self, other: &Self) -> Ordering {
        self.0.iter().zip(&other.0).map(|(a, b)| compare_segments(a, b)).find(|o| o.is_ne()).unwrap_or_else(|| self.0.len().cmp(&other.0.len()))
    }
}

impl PartialOrd for ItemNumber {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[cfg(test)]
mod tests;
