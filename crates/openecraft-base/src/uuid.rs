//! UUIDs of version 7 (RFC 9562): 48 bits of Unix time in milliseconds, then random
//! bits, written as 36 lowercase characters (`0190c5d2-…`). The hidden IDs of library
//! items. No dependency: the time is the system's and the random bits come from the
//! hash seeds of std and a counter. The clock and the random numbers are also offered on
//! their own ([`now_ms`], [`random`]): the operation journal takes its session names and
//! times from them. A program in the browser, where std has no clock (it panics there) and
//! fixed hash seeds, must install both with [`set_source`].

use std::hash::{BuildHasher, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;

/// The clock (milliseconds since 1970) and the random numbers of a platform.
#[derive(Clone, Copy)]
struct Source {
    now_ms: fn() -> u64,
    random: fn() -> u64,
}

static SOURCE: OnceLock<Source> = OnceLock::new();
static COUNTER: AtomicU64 = AtomicU64::new(0);

/// Makes [`v7`], [`now_ms`] and [`random`] (library item IDs, the operation journal) take
/// their time and random bits from these functions (the browser's clock and random
/// numbers); the first call wins.
pub fn set_source(now_ms: fn() -> u64, random: fn() -> u64) {
    let _ = SOURCE.set(Source { now_ms, random });
}

fn system_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// Milliseconds since 1970 by the clock of [`set_source`], else the system's.
pub fn now_ms() -> u64 {
    SOURCE.get().map_or_else(system_ms, |s| (s.now_ms)())
}

/// A random number of [`set_source`], else from the hash seeds of std and a counter (never
/// the same twice in a run).
pub fn random() -> u64 {
    let count = COUNTER.fetch_add(1, Ordering::Relaxed);
    let extra = SOURCE.get().map_or(0, |s| (s.random)());
    hashed(count, now_ms(), extra) ^ extra
}

fn hashed(count: u64, ms: u64, salt: u64) -> u64 {
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u64(count);
    h.write_u64(ms);
    h.write_u64(salt);
    h.finish()
}

/// A new UUID of version 7.
pub fn v7() -> String {
    let source = SOURCE.get().copied();
    let ms = now_ms();
    let count = COUNTER.fetch_add(1, Ordering::Relaxed);
    let extra = source.map_or(0, |s| (s.random)() ^ (s.random)().rotate_left(29));
    // The counter in the first random bits keeps IDs of one run apart even with fixed hash seeds.
    let (a, b) = (hashed(count, ms, extra), hashed(!count, ms, extra.rotate_left(17)) ^ count.rotate_left(40));
    format_v7(ms, a, b)
}

/// The text of a UUID of version 7 with this time and these random bits.
fn format_v7(ms: u64, a: u64, b: u64) -> String {
    let ms = ms & 0xffff_ffff_ffff;
    let rand_a = a & 0x0fff;
    let rand_b = b & 0x3fff_ffff_ffff_ffff;
    let hi = ms << 16 | 0x7000 | rand_a;
    let lo = 0x8000_0000_0000_0000 | rand_b;
    format!("{:08x}-{:04x}-{:04x}-{:04x}-{:012x}", hi >> 32, (hi >> 16) & 0xffff, hi & 0xffff, lo >> 48, lo & 0xffff_ffff_ffff)
}

/// The text is a UUID of version 7 as [`v7`] writes it.
pub fn is_v7(text: &str) -> bool {
    let b = text.as_bytes();
    b.len() == 36
        && b.iter().enumerate().all(|(i, c)| if matches!(i, 8 | 13 | 18 | 23) { *c == b'-' } else { c.is_ascii_digit() || (b'a'..=b'f').contains(c) })
        && b[14] == b'7'
        && matches!(b[19], b'8' | b'9' | b'a' | b'b')
}

/// The time of a UUID of version 7 in milliseconds since 1970.
pub fn millis(text: &str) -> Option<u64> {
    if !is_v7(text) {
        return None;
    }
    Some(u64::from_str_radix(&text[..8], 16).ok()? << 16 | u64::from_str_radix(&text[9..13], 16).ok()?)
}

#[cfg(test)]
mod tests;
