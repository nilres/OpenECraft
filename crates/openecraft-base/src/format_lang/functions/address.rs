//! PLC addresses: text of a byte and a bit joined by a point (`2.3`; a byte alone is
//! `2.0`), after an operand as the project writes it (`I0.6`, `E1.7`, `%IX1.7`, `Q0.0`:
//! an optional `%` and letters), which a result keeps. A number is an address only when it
//! is whole (a byte alone): `1.10` as a number would read as `1.1`. The functions take
//! apart and step such an address; a result is an address again, as text, so a counter of
//! a numbering scheme can step it with them. What the manufacturer's pages leave open is
//! fixed here and does not change in a minor version:
//!
//! - `address_add(a, bits)` counts bit by bit with 8 bits to a byte; `address_add(a, bits,
//!   startbit, bitsize)` uses only the bits `startbit` to `startbit + bitsize - 1` of every
//!   byte (`address_add("0.5", 5, 4, 4)` is `1.6`) and refuses an address outside them;
//!   without `bitsize` the bits run from `startbit` to the end of the byte
//!   (`address_add("0.7", 1, 4)` is `1.4`), so the start bit is then 0 to 7.
//! - `address_byte_add(a, bytes)` moves the byte and keeps the bit.
//! - `address_word_add(a, bits)` counts word by word: 16 bits to a word, two bytes to a
//!   word, so the bit runs to 15 and the byte keeps its parity (`address_word_add("0.0", 20)`
//!   is `2.4`).
//! - `address_next_even_byte(a)` is the next even byte after the address, at bit 0, also
//!   from an even byte (`0.0` gives `2.0`, `1.5` gives `2.0`).
//!
//! Reading an address checks no bit, since a word address has bits up to 15: only the
//! functions that count bits refuse one outside the bits they count (`address_add` and
//! `address_word_add`); `address_byte`, `address_bit`, `address_byte_add` and
//! `address_next_even_byte` take any bit (`address_byte_add("2.9", 1)` is `3.9`).

use super::{cheap, function, whole, Function};
use crate::format_lang::value::Value;
use openecraft_i18n::tr_fmt;

pub(in crate::format_lang) const FUNCTIONS: &[Function] = &[
    function("address_byte", 1, Some(1), cheap, |a| Ok(Value::Num(parse(&a[0])?.1 as f64))),
    function("address_bit", 1, Some(1), cheap, |a| Ok(Value::Num(parse(&a[0])?.2 as f64))),
    function("address_add", 2, Some(4), cheap, add),
    function("address_byte_add", 2, Some(2), cheap, byte_add),
    function("address_word_add", 2, Some(2), cheap, word_add),
    function("address_next_even_byte", 1, Some(1), cheap, next_even_byte),
];

/// The largest byte or bit of an address (exclusive).
const LIMIT: i64 = 1 << 31;

fn bad(v: &Value) -> String {
    tr_fmt!("{} is not an address (byte.bit, e.g. 2.3)", v.text())
}

/// The operand, the byte and the bit of an address: `I2.3`, `2.3`, or a byte alone.
fn parse(v: &Value) -> Result<(String, i64, i64), String> {
    if matches!(v, Value::Num(x) if x.fract() != 0.0) {
        return Err(bad(v));
    }
    let text = v.text();
    let text = text.trim();
    let body = text.strip_prefix('%').unwrap_or(text);
    let rest = body.trim_start_matches(|c: char| c.is_ascii_alphabetic());
    if text.starts_with('%') && rest.len() == body.len() {
        return Err(bad(v));
    }
    let operand = &text[..text.len() - rest.len()];
    let (byte, bit) = rest.split_once('.').unwrap_or((rest, "0"));
    let part = |t: &str| -> Result<i64, String> {
        if t.is_empty() || !t.bytes().all(|b| b.is_ascii_digit()) {
            return Err(bad(v));
        }
        t.parse::<i64>().ok().filter(|n| *n < LIMIT).ok_or_else(|| bad(v))
    };
    Ok((operand.to_string(), part(byte)?, part(bit)?))
}

fn address(operand: &str, byte: i64, bit: i64) -> Result<Value, String> {
    if !(0..LIMIT).contains(&byte) {
        return Err(tr_fmt!("The address {} is out of range", format!("{operand}{byte}.{bit}")));
    }
    Ok(Value::Text(format!("{operand}{byte}.{bit}")))
}

fn amount(v: &Value) -> Result<i64, String> {
    whole(v).and_then(|n| if n.abs() < LIMIT * 16 { Ok(n) } else { Err(tr_fmt!("{} is too large for an address", n)) })
}

fn outside(a: &Value, from: i64, to: i64) -> String {
    tr_fmt!("The bit of {} is outside the bits {} to {}", a.text(), from, to)
}

/// `address_add(a, bits, startbit, bitsize)`: the bits from `startbit` on, `bitsize` of them, of every byte.
fn add(a: &[Value]) -> Result<Value, String> {
    let (operand, byte, bit) = parse(&a[0])?;
    let bits = amount(&a[1])?;
    let start = a.get(2).map_or(Ok(0), amount)?;
    if a.len() < 4 && start >= 8 {
        return Err(tr_fmt!("Without a bit width the start bit is one of the bits of a byte, 0 to 7, not {}", start));
    }
    let size = a.get(3).map_or(Ok(8 - start), amount)?;
    if start < 0 || size < 1 {
        return Err(tr_fmt!("The bits of an address must start at 0 or above and be at least 1"));
    }
    if bit < start || bit >= start + size {
        return Err(outside(&a[0], start, start + size - 1));
    }
    let at = bit - start + bits;
    address(&operand, byte + at.div_euclid(size), start + at.rem_euclid(size))
}

fn byte_add(a: &[Value]) -> Result<Value, String> {
    let (operand, byte, bit) = parse(&a[0])?;
    address(&operand, byte + amount(&a[1])?, bit)
}

fn word_add(a: &[Value]) -> Result<Value, String> {
    let (operand, byte, bit) = parse(&a[0])?;
    if bit > 15 {
        return Err(outside(&a[0], 0, 15));
    }
    let at = bit + amount(&a[1])?;
    address(&operand, byte + 2 * at.div_euclid(16), at.rem_euclid(16))
}

fn next_even_byte(a: &[Value]) -> Result<Value, String> {
    let (operand, byte, _) = parse(&a[0])?;
    address(&operand, byte + 2 - byte % 2, 0)
}

#[cfg(test)]
mod tests;
