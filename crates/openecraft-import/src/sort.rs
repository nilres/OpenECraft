//! The order of names.

use openecraft_parts::NaturalKey;

/// What names are sorted by: K2 before K10, upper and lower case and leading zeros alike.
pub fn natural(name: &str) -> NaturalKey {
    let mut out = String::with_capacity(name.len());
    let mut rest = name.chars().peekable();
    let mut in_number = false;
    while let Some(c) = rest.next() {
        let leading = c == '0' && !in_number && rest.peek().is_some_and(char::is_ascii_digit);
        if !leading {
            in_number = c.is_ascii_digit();
            out.extend(c.to_lowercase());
        }
    }
    NaturalKey::new(&out)
}

#[cfg(test)]
mod tests;
