//! The file of a part: `<prefix>/<rest>.json` below the folder of the parts, one file per
//! part number (plan 3.25, "Part file names"). The prefix is the text before the first `.`
//! of the number (the manufacturer, `SIE` of `SIE.3RT2015-1BB41`), `_` for a number without
//! one; the rest is the text after it, or the whole number.
//!
//! The name is only a safe form of the number, the same on every system: readers take the
//! number from the file (`"number"`, its second line), never from its name.
//!
//! - `/ \ : * ? " < > |`, control characters and `%` are written `%` and two hex digits of
//!   each of their bytes, as are a trailing dot or space (Windows drops them).
//! - A name whose text before its first dot is a reserved name of Windows (`CON`, `PRN`,
//!   `AUX`, `NUL`, `COM1` to `COM9`, `LPT1` to `LPT9`, in any case) gets a `%` before it.
//! - A number with a lower-case letter, or whose file name would pass [`MAX`] characters,
//!   gets `~` and 8 hex digits of the BLAKE3 hash of the exact number (the name cut to fit),
//!   so two numbers that differ only in case never share a file on Windows or macOS.
//! - The prefix folder is written in upper case: `sie.x` and `SIE.y` share the folder `SIE`
//!   on every system, as a file system that ignores case would make them share it anyway.
//!
//! Two different numbers never get the same name, apart from a clash of the 32 bits of
//! the hash.

/// The longest file name (without `.json`) and prefix folder, in characters.
pub const MAX: usize = 100;

/// The prefix folder of a number without a `.`.
pub const NO_PREFIX: &str = "_";

/// Characters no file system takes in a name, and the escape character itself.
const UNSAFE: &str = "/\\:*?\"<>|%";

/// The names Windows reserves for devices, also with an extension.
const RESERVED: [&str; 22] =
    ["CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9"];

/// The path of the file of the part `number` below the folder of the parts, without the
/// extension: `SIE/3RT2015-1BB41` for `SIE.3RT2015-1BB41`.
pub fn stem(number: &str) -> String {
    let (prefix, rest) = match number.split_once('.') {
        Some((prefix, rest)) => (escape(&prefix.to_uppercase()), rest),
        None => (NO_PREFIX.to_string(), number),
    };
    // A prefix that is `_` itself is not that of a number without one.
    let prefix = if prefix == NO_PREFIX && number.contains('.') { "%5F".to_string() } else { prefix };
    let (prefix, cut) = fit(prefix, MAX);
    let rest = escape(rest);
    let hashed = cut || number.chars().any(char::is_lowercase) || rest.chars().count() > MAX;
    let rest = if hashed {
        let (rest, _) = fit(rest, MAX - 9);
        format!("{rest}~{}", &blake3::hash(number.as_bytes()).to_hex()[..8])
    } else {
        rest
    };
    format!("{}/{}", safe(prefix), safe(rest))
}

/// `text` with the characters a file name cannot hold written as `%XX`.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if UNSAFE.contains(c) || c.is_control() {
            let mut bytes = [0; 4];
            for b in c.encode_utf8(&mut bytes).bytes() {
                out.push_str(&format!("%{b:02X}"));
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// `text` cut to `max` characters, never inside a `%XX`; whether it was cut.
fn fit(text: String, max: usize) -> (String, bool) {
    if text.chars().count() <= max {
        return (text, false);
    }
    let mut cut: String = text.chars().take(max).collect();
    // A `%` in the last two places starts an escape that was cut off.
    if let Some(at) = cut.char_indices().rev().take(2).find(|(_, c)| *c == '%').map(|(at, _)| at) {
        cut.truncate(at);
    }
    (cut, true)
}

/// A name Windows takes as it is: empty, with a trailing dot or space, or a reserved name
/// written differently.
fn safe(name: String) -> String {
    if name.is_empty() {
        return "%".into();
    }
    let name = match name.chars().last() {
        Some(last @ ('.' | ' ')) => format!("{}%{:02X}", &name[..name.len() - 1], last as u8),
        _ => name,
    };
    let base = name.split('.').next().unwrap_or_default().trim_end_matches(' ');
    if RESERVED.iter().any(|reserved| base.eq_ignore_ascii_case(reserved)) {
        format!("%{name}")
    } else {
        name
    }
}

#[cfg(test)]
mod tests;
