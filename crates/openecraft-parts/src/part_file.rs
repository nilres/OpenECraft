//! The file of a part: `<prefix>/<rest>.json` below the folder of the parts, one file per
//! part number (plan 3.25, "Part file names"). The prefix is the text before the first `.`
//! of the number (the manufacturer, `SIE` of `SIE.3RT2015-1BB41`), `_` for a number without
//! one; the rest is the text after it, or the whole number.
//!
//! The name is only a safe form of the number, the same on every system: readers take the
//! number from the file (`"number"`, its second line), never from its name. A `/` in the
//! number stays in the number and is written `%2F` in the file name, so
//! `TB.LNPG/M63` is `TB/LNPG%2FM63.json`.
//!
//! - The name is ASCII: every byte of the UTF-8 number outside letters, digits and
//!   ` -_+=.#()[]{},;'!@$&^` is written `%` and two hex digits (upper case), `%` and `~`
//!   included. So a character is a byte, no file system normalizes it (NFC, NFD), folds its
//!   case or counts it longer, and the browser's file access takes every name.
//! - A leading dot, a leading or trailing space and a trailing dot are written so as well
//!   (hidden files, names Windows trims).
//! - A name whose text before its first dot is a reserved name of Windows (`CON`, `PRN`,
//!   `AUX`, `NUL`, `COM0` to `COM9`, `LPT0` to `LPT9`, `CONIN$`, `CONOUT$`, in any case) gets a
//!   `%` before it.
//! - A number with a lower-case letter, or a name cut to [`MAX_REST`] or [`MAX_PREFIX`]
//!   characters, gets `~` and 8 hex digits of the BLAKE3 hash of the exact number on its file
//!   name, so two numbers that differ only in case never share a file on Windows or macOS.
//! - The prefix folder is written in upper case: `sie.x` and `SIE.y` share the folder `SIE`
//!   on every system, as a file system that ignores case would make them share it anyway. A
//!   prefix of one letter `A` to `F` is written `%41` to `%46`: the part files of layouts
//!   before 6 were spread over folders `0` to `9` and `a` to `f`, the same folders where case
//!   is ignored.
//!
//! Two different numbers never get the same name, apart from a clash of the 32 bits of
//! the hash.

/// The longest prefix folder, in characters (bytes: the name is ASCII).
pub const MAX_PREFIX: usize = 16;
/// The longest file name without `.json`, the hash included.
pub const MAX_REST: usize = 60;

/// The prefix folder of a number without a `.`.
pub const NO_PREFIX: &str = "_";

/// The characters besides ASCII letters and digits a name holds as they are.
const PLAIN: &str = " -_+=.#()[]{},;'!@$&^";

/// The names Windows reserves for devices, also with an extension (`CONIN$` and `CONOUT$`: git
/// for Windows refuses a path with them). The superscript digits never reach a name (they are
/// escaped), but are reserved all the same.
const RESERVED: [&str; 32] = [
    "CON", "CONIN$", "CONOUT$", "PRN", "AUX", "NUL", "COM0", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9", "COM\u{b9}", "COM\u{b2}", "COM\u{b3}", "LPT0", "LPT1", "LPT2", "LPT3", "LPT4",
    "LPT5", "LPT6", "LPT7", "LPT8", "LPT9", "LPT\u{b9}", "LPT\u{b2}", "LPT\u{b3}",
];

/// The path of the file of the part `number` below the folder of the parts, without the
/// extension: `SIE/3RT2015-1BB41` for `SIE.3RT2015-1BB41`, `TB/LNPG%2FM63` for `TB.LNPG/M63`.
pub fn stem(number: &str) -> String {
    let (prefix, rest) = match number.split_once('.') {
        Some((prefix, rest)) => (escape(&prefix.to_ascii_uppercase()), rest),
        None => (NO_PREFIX.to_string(), number),
    };
    // A prefix that is `_` itself is not that of a number without one; one hex letter is not
    // an older spread folder.
    let prefix = match prefix.as_str() {
        NO_PREFIX if number.contains('.') => "%5F".to_string(),
        "A" | "B" | "C" | "D" | "E" | "F" => format!("%{:02X}", prefix.as_bytes()[0]),
        _ => prefix,
    };
    let (prefix, cut) = fit(prefix, MAX_PREFIX);
    let rest = escape(rest);
    let hashed = cut || number.bytes().any(|b| b.is_ascii_lowercase()) || rest.len() > MAX_REST;
    let rest = if hashed {
        let (rest, _) = fit(rest, MAX_REST - 9);
        format!("{rest}~{}", &blake3::hash(number.as_bytes()).to_hex()[..8])
    } else {
        rest
    };
    format!("{}/{}", safe(prefix), safe(rest))
}

/// `text` with every byte outside [`PLAIN`] and ASCII letters and digits written as `%XX`.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || PLAIN.as_bytes().contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// `text` (ASCII) cut to `max` characters, never inside a `%XX`; whether it was cut.
fn fit(mut text: String, max: usize) -> (String, bool) {
    if text.len() <= max {
        return (text, false);
    }
    text.truncate(max);
    // A `%` in the last two places starts an escape that was cut off.
    let tail = max.saturating_sub(2);
    if let Some(at) = text[tail..].find('%') {
        text.truncate(tail + at);
    }
    (text, true)
}

/// A name every system takes as it is: not empty, no dot first, no space first or last, no
/// dot last, no reserved name.
fn safe(mut name: String) -> String {
    if name.is_empty() {
        return "%".into();
    }
    if let Some(last @ (b'.' | b' ')) = name.bytes().last() {
        name.truncate(name.len() - 1);
        name.push_str(&format!("%{last:02X}"));
    }
    if let Some(first @ (b'.' | b' ')) = name.bytes().next() {
        name = format!("%{first:02X}{}", &name[1..]);
    }
    let base = name.split('.').next().unwrap_or_default().trim_end_matches(' ');
    if RESERVED.iter().any(|reserved| base.eq_ignore_ascii_case(reserved)) {
        format!("%{name}")
    } else {
        name
    }
}

#[cfg(test)]
mod tests;
