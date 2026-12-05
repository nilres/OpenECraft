//! PLC addresses: text of a byte and a bit joined by a point (`2.3`; a byte alone is
//! `2.0`). The functions take apart and step such an address; a result is an address
//! again, as text, so a counter of a numbering scheme can step it with them. What the
//! manufacturer's pages leave open is fixed here and does not change in a minor version:
//!
//! - `address_add(a, bits)` counts bit by bit with 8 bits to a byte; `address_add(a, bits,
//!   startbit, bitsize)` uses only the bits `startbit` to `startbit + bitsize - 1` of every
//!   byte (`address_add("0.5", 5, 4, 4)` is `1.6`) and refuses an address outside them.
//! - `address_byte_add(a, bytes)` moves the byte and keeps the bit.
//! - `address_word_add(a, bits)` counts word by word: 16 bits to a word, two bytes to a
//!   word, so the bit runs to 15 and the byte keeps its parity (`address_word_add("0.0", 20)`
//!   is `2.4`).
//! - `address_next_even_byte(a)` is the next even byte after the address, at bit 0, also
//!   from an even byte (`0.0` gives `2.0`, `1.5` gives `2.0`).

use super::{cheap, function, whole, Function};
use crate::format_lang::value::Value;
use openecraft_i18n::tr_fmt;

pub(in crate::format_lang) const FUNCTIONS: &[Function] = &[
    function("address_byte", 1, Some(1), cheap, |a| Ok(Value::Num(parse(&a[0])?.0 as f64))),
    function("address_bit", 1, Some(1), cheap, |a| Ok(Value::Num(parse(&a[0])?.1 as f64))),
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

/// The byte and the bit of an address: `2.3`, or a byte alone.
fn parse(v: &Value) -> Result<(i64, i64), String> {
    let text = v.text();
    let (byte, bit) = text.trim().split_once('.').unwrap_or((text.trim(), "0"));
    let part = |t: &str| -> Result<i64, String> {
        if t.is_empty() || !t.bytes().all(|b| b.is_ascii_digit()) {
            return Err(bad(v));
        }
        t.parse::<i64>().ok().filter(|n| *n < LIMIT).ok_or_else(|| bad(v))
    };
    Ok((part(byte)?, part(bit)?))
}

fn address(byte: i64, bit: i64) -> Result<Value, String> {
    if !(0..LIMIT).contains(&byte) {
        return Err(tr_fmt!("The address {} is out of range", format!("{byte}.{bit}")));
    }
    Ok(Value::Text(format!("{byte}.{bit}")))
}

fn amount(v: &Value) -> Result<i64, String> {
    whole(v).and_then(|n| if n.abs() < LIMIT * 16 { Ok(n) } else { Err(tr_fmt!("{} is too large for an address", n)) })
}

fn outside(a: &Value, from: i64, to: i64) -> String {
    tr_fmt!("The bit of {} is outside the bits {} to {}", a.text(), from, to)
}

/// `address_add(a, bits, startbit, bitsize)`: the bits from `startbit` on, `bitsize` of them, of every byte.
fn add(a: &[Value]) -> Result<Value, String> {
    let (byte, bit) = parse(&a[0])?;
    let bits = amount(&a[1])?;
    let start = a.get(2).map_or(Ok(0), amount)?;
    let size = a.get(3).map_or(Ok(8), amount)?;
    if start < 0 || size < 1 {
        return Err(tr_fmt!("The bits of an address must start at 0 or above and be at least 1"));
    }
    if bit < start || bit >= start + size {
        return Err(outside(&a[0], start, start + size - 1));
    }
    let at = bit - start + bits;
    address(byte + at.div_euclid(size), start + at.rem_euclid(size))
}

fn byte_add(a: &[Value]) -> Result<Value, String> {
    let (byte, bit) = parse(&a[0])?;
    address(byte + amount(&a[1])?, bit)
}

fn word_add(a: &[Value]) -> Result<Value, String> {
    let (byte, bit) = parse(&a[0])?;
    if bit > 15 {
        return Err(outside(&a[0], 0, 15));
    }
    let at = bit + amount(&a[1])?;
    address(byte + 2 * at.div_euclid(16), at.rem_euclid(16))
}

fn next_even_byte(a: &[Value]) -> Result<Value, String> {
    let (byte, _) = parse(&a[0])?;
    address(byte + 2 - byte % 2, 0)
}

#[cfg(test)]
mod tests;
