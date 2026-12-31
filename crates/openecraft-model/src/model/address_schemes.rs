//! PLC address schemes of the project (roadmap F10.4): a library kind whose items say how the addresses of a station
//! read, beside the built-in formats ([`super::plc_hw::Scheme`]). A pattern is text with counters in braces
//! (`X{point:o}`, `{word}.{bit16:02}`), so that an address is written and read back by the same rule.

use super::plc_hw::Address;
use super::Project;
use openecraft_i18n::{tr, tr_fmt};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;

/// The library kind.
pub const KIND: &str = "address_scheme";

/// The word addresses of a scheme that names none.
const WORDS: [&str; 2] = ["IW{byte}", "QW{byte}"];

/// How the addresses of the stations that name it read.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AddressScheme {
    /// Its key as a library item ([`KIND`]).
    pub name: String,
    /// The bit addresses.
    pub input: String,
    pub output: String,
    /// The word addresses; empty: `IW0` / `QW0`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub analog_input: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub analog_output: String,
}

/// What a counter of a pattern counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Count {
    Byte,
    /// The bit in its byte, 0 to 7.
    Bit,
    /// Pairs of bytes from 0.
    Word,
    /// The bit in its word, 0 to 15: the even byte first.
    Bit16,
    /// All bits from the first of byte 0.
    Point,
}

impl Count {
    pub const ALL: [(Count, &'static str); 5] =
        [(Count::Byte, "byte"), (Count::Bit, "bit"), (Count::Word, "word"), (Count::Bit16, "bit16"), (Count::Point, "point")];
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Element {
    Text(String),
    Counter { count: Count, first: u32, digits: usize, base: u32 },
}

/// The elements of an address: text and counters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pattern(Vec<Element>);

impl Pattern {
    /// Reads `X{point+1:03o}`: text and counters; after `+` the number of the first, after `:` the fewest digits
    /// (behind a 0) and the base, `o` octal or `x` hexadecimal.
    pub fn parse(text: &str) -> Result<Pattern, String> {
        let mut out = Vec::new();
        let mut rest = text.trim();
        while !rest.is_empty() {
            let Some(at) = rest.find(['{', '}']) else {
                out.push(Element::Text(rest.into()));
                break;
            };
            if at > 0 {
                out.push(Element::Text(rest[..at].into()));
            }
            let (counter, behind) = rest[at..].strip_prefix('{').and_then(|r| r.split_once('}')).ok_or_else(|| tr_fmt!("Address format {}: a brace has no counterpart", text))?;
            out.push(counter_of(counter).ok_or_else(|| tr_fmt!("Address format {}: unknown counter {}", text, format!("{{{counter}}}")))?);
            rest = behind;
        }
        for pair in out.windows(2) {
            if let [Element::Counter { base, .. }, next] = pair {
                if !matches!(next, Element::Text(t) if t.chars().next().is_some_and(|c| !c.is_digit(*base))) {
                    return Err(tr_fmt!("Address format {}: a counter needs text behind it that is no digit", text));
                }
            }
        }
        Ok(Pattern(out))
    }

    fn has(&self, count: Count) -> bool {
        self.0.iter().any(|e| matches!(e, Element::Counter { count: c, .. } if *c == count))
    }

    /// Whether its counters name every bit, or every word with `analog`.
    fn is_complete(&self, analog: bool) -> bool {
        if analog {
            return (self.has(Count::Byte) || self.has(Count::Word)) && !self.has(Count::Bit) && !self.has(Count::Bit16) && !self.has(Count::Point);
        }
        self.has(Count::Point) || self.has(Count::Byte) && (self.has(Count::Bit) || self.has(Count::Bit16)) || self.has(Count::Word) && self.has(Count::Bit16)
    }

    fn write(&self, byte: u32, bit: u32) -> String {
        self.0.iter().map(|e| match e {
            Element::Text(t) => t.clone(),
            Element::Counter { count, first, digits, base } => {
                let n = u64::from(*first) + match count {
                    Count::Byte => u64::from(byte),
                    Count::Bit => u64::from(bit),
                    Count::Word => u64::from(byte / 2),
                    Count::Bit16 => u64::from(byte % 2 * 8 + bit),
                    Count::Point => u64::from(byte) * 8 + u64::from(bit),
                };
                match base {
                    8 => format!("{n:0digits$o}"),
                    16 => format!("{n:0digits$X}"),
                    _ => format!("{n:0digits$}"),
                }
            }
        }).collect()
    }

    /// The byte and bit of an address written by it.
    fn read(&self, text: &str) -> Option<(u32, u32)> {
        let (mut rest, mut byte, mut bit) = (text, 0, 0);
        for e in &self.0 {
            match e {
                Element::Text(t) => {
                    let (head, tail) = rest.split_at_checked(t.len())?;
                    rest = head.eq_ignore_ascii_case(t).then_some(tail)?;
                }
                Element::Counter { count, first, base, .. } => {
                    let end = rest.find(|c: char| !c.is_digit(*base)).unwrap_or(rest.len());
                    let n = u32::from_str_radix(&rest[..end], *base).ok()?.checked_sub(*first)?;
                    rest = &rest[end..];
                    match count {
                        Count::Byte => byte = n,
                        Count::Bit => bit = n,
                        Count::Word => byte = n.checked_mul(2)? + byte % 2,
                        Count::Bit16 => (byte, bit) = (byte / 2 * 2 + n / 8, n % 8),
                        Count::Point => (byte, bit) = (n / 8, n % 8),
                    }
                }
            }
        }
        // Digits or counters that contradict each other are no address of the pattern.
        (bit < 8 && rest.is_empty() && self.write(byte, bit).eq_ignore_ascii_case(text)).then_some((byte, bit))
    }
}

fn counter_of(text: &str) -> Option<Element> {
    let (head, format) = text.split_once(':').unwrap_or((text, ""));
    let (name, first) = head.split_once('+').map_or(Some((head, 0)), |(n, f)| Some((n, f.trim().parse().ok()?)))?;
    let count = Count::ALL.iter().find(|(_, key)| *key == name.trim()).map(|(c, _)| *c)?;
    let format = format.trim();
    let (width, base) = if let Some(w) = format.strip_suffix('o') { (w, 8) } else if let Some(w) = format.strip_suffix('x') { (w, 16) } else { (format, 10) };
    let digits = if width.is_empty() { 1 } else { width.strip_prefix('0')?.parse().ok().filter(|d| (1..=9).contains(d))? };
    Some(Element::Counter { count, first, digits, base })
}

impl AddressScheme {
    fn pattern(&self, input: bool, analog: bool) -> Option<Pattern> {
        Pattern::parse(self.text(input, analog)).ok().filter(|p| p.is_complete(analog))
    }

    fn text(&self, input: bool, analog: bool) -> &str {
        match (input, analog) {
            (true, false) => &self.input,
            (false, false) => &self.output,
            (true, true) if self.analog_input.trim().is_empty() => WORDS[0],
            (false, true) if self.analog_output.trim().is_empty() => WORDS[1],
            (true, true) => &self.analog_input,
            (false, true) => &self.analog_output,
        }
    }

    /// Whether it can write and read the addresses of a station; else why not.
    pub fn check(&self) -> Result<(), String> {
        if self.name.trim().is_empty() {
            return Err(tr("An address scheme needs a name").into());
        }
        let mut patterns = Vec::new();
        for (input, analog) in [(true, false), (false, false), (true, true), (false, true)] {
            let text = self.text(input, analog);
            let pattern = Pattern::parse(text)?;
            if !pattern.is_complete(analog) {
                return Err(if analog {
                    tr_fmt!("Address format {}: an analog address counts bytes or words", text)
                } else {
                    tr_fmt!("Address format {}: a digital address counts points, or bytes or words and their bits", text)
                });
            }
            patterns.push((text, pattern));
        }
        let places = || (0..200).chain([1000, 1249, 1250, 4000, 9999]).flat_map(|byte| (0..8).map(move |bit| (byte, bit)));
        for (i, (a, p)) in patterns.iter().enumerate() {
            for (b, q) in patterns.iter().skip(i + 1) {
                if places().any(|(byte, bit)| q.read(&p.write(byte, bit)).is_some() || p.read(&q.write(byte, bit)).is_some()) {
                    return Err(tr_fmt!("Address formats {} and {} write the same addresses", a, b));
                }
            }
        }
        Ok(())
    }

    /// The address of a bit.
    pub fn bit(&self, input: bool, byte: u32, bit: u32) -> Option<String> {
        self.pattern(input, false).map(|p| p.write(byte, bit))
    }

    /// The address of a word; none where the format cannot name the byte (an odd one by words).
    pub fn word(&self, input: bool, byte: u32) -> Option<String> {
        let p = self.pattern(input, true)?;
        let text = p.write(byte, 0);
        (p.read(&text)?.0 == byte).then_some(text)
    }

    /// The bit an address of the scheme names.
    pub fn read_bit(&self, text: &str) -> Option<Address> {
        [true, false].into_iter().find_map(|input| {
            let (byte, bit) = self.pattern(input, false)?.read(text.trim())?;
            Some(Address { input, byte, bit, slot: None })
        })
    }

    /// Direction and byte of the word an address of the scheme names.
    pub fn read_word(&self, text: &str) -> Option<(bool, u32)> {
        [true, false].into_iter().find_map(|input| Some((input, self.pattern(input, true)?.read(text.trim())?.0)))
    }
}

/// The scheme the station of `card` names, if the project or a standard has it.
pub fn of_card<'a>(prj: &'a Project, card: &str) -> Option<&'a AddressScheme> {
    let name = &prj.plc.station_by_id(prj.plc_cards.get(card)?.station)?.address_scheme;
    if name.is_empty() { None } else { prj.library_address_scheme(name) }
}

/// An address of `card` as the built-in formats write it (`I0.0`, `IW64`), which the code that reads addresses takes;
/// a text its scheme did not write stays.
pub fn standard<'t>(prj: &Project, card: &str, text: &'t str) -> Cow<'t, str> {
    let Some(scheme) = of_card(prj, card).filter(|_| !text.trim().is_empty()) else { return text.into() };
    let letter = |input: bool| if input { 'I' } else { 'Q' };
    if let Some(a) = scheme.read_bit(text) {
        return format!("{}{}.{}", letter(a.input), a.byte, a.bit).into();
    }
    scheme.read_word(text).map_or(Cow::Borrowed(text), |(input, byte)| format!("{}W{byte}", letter(input)).into())
}

#[cfg(test)]
mod tests;
