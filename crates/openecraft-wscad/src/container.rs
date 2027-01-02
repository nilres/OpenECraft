//! The container of the page files (`.wsELD` and the other page kinds) and symbol libraries (`.wsLIB`).
//!
//! Worked out from the files of three sample projects alone: 397 page and settings files, every one read. All
//! numbers are little-endian. 12 bytes, in all files the same, are followed by five entries of 19 bytes: 1 for used,
//! the number of the section, a byte of unknown meaning, offset and length (u32) and eight zero bytes. Section 1
//! holds the page. It starts with four bytes of version, the unpacked size, the lengths of key and initialisation
//! vector (32 and 16), key and vector in clear, and the first two bytes of the key and the first of the vector once
//! more. The rest is a gzip stream in AES-256-CBC; unpacked, the version comes again, then XML in UTF-8.

use std::io::Read;

use aes::cipher::{Array, BlockCipherDecrypt, KeyInit};
use aes::Aes256;
use openecraft_i18n::{tr, tr_fmt};

/// The first bytes of every file seen. The eight after them never change either, but what they say is unknown: a file
/// that differs there is still tried.
const SIGNATURE: [u8; 4] = [1, 2, 0, 0];
/// Where the section table starts.
const TABLE: usize = 12;
/// Size of one entry of the section table that follows the signature.
const ENTRY: usize = 19;
/// Number of table entries; the last two are always empty in the samples.
const ENTRIES: usize = 5;
/// Table number of the section with the main content.
const MAIN: u8 = 1;
const KEY: usize = 32;
const BLOCK: usize = 16;
/// Upper limit for the unpacked size of one section.
const MAX_UNPACKED: u64 = 256 * 1024 * 1024;

/// True if the data starts like a container of this kind.
pub fn is_container(data: &[u8]) -> bool {
    data.starts_with(&SIGNATURE)
}

/// The main text of the file.
pub fn content(data: &[u8]) -> Result<String, String> {
    if !is_container(data) {
        return Err(tr("not a WSCAD file").into());
    }
    let plain = unpack(find_section(data, MAIN)?)?;
    String::from_utf8(plain).map_err(|e| tr_fmt!("the content is not UTF-8: {}", e))
}

/// Little-endian 32-bit number at `at`.
fn number(data: &[u8], at: usize) -> Result<u32, String> {
    let end = at.checked_add(4).ok_or(tr("a packed section is damaged"))?;
    let bytes = data.get(at..end).and_then(|b| <[u8; 4]>::try_from(b).ok());
    bytes
        .map(u32::from_le_bytes)
        .ok_or_else(|| tr("a packed section is damaged").into())
}

/// A number used as a position or length.
fn position(data: &[u8], at: usize) -> Result<usize, String> {
    usize::try_from(number(data, at)?).map_err(|e| e.to_string())
}

/// Looks the section up in the table. An entry is: used flag, section number,
/// one byte of unknown meaning, offset, length, eight bytes that are zero.
fn find_section(data: &[u8], wanted: u8) -> Result<&[u8], String> {
    for index in 0..ENTRIES {
        let at = TABLE + index * ENTRY;
        let tag = data.get(at..at + 2).ok_or(tr("the file has no content"))?;
        if tag != [1, wanted] {
            continue;
        }
        let start = position(data, at + 3)?;
        let length = position(data, at + 7)?;
        let end = start.checked_add(length).ok_or_else(|| tr_fmt!("section {} reaches beyond the end of the file", wanted))?;
        return data
            .get(start..end)
            .ok_or_else(|| tr_fmt!("section {} reaches beyond the end of the file", wanted));
    }
    Err(tr("the file has no content").into())
}

/// Takes `count` bytes off the front of `rest`.
fn take<'a>(rest: &mut &'a [u8], count: usize) -> Result<&'a [u8], String> {
    let (head, tail) = rest
        .split_at_checked(count)
        .ok_or(tr("a packed section is damaged"))?;
    *rest = tail;
    Ok(head)
}

/// Decrypts and unpacks one encrypted section. The unpacked data repeats the
/// four tag bytes of the section; they are checked and left out.
fn unpack(section: &[u8]) -> Result<Vec<u8>, String> {
    let mut rest = section;
    let tag = take(&mut rest, 4)?;
    let size = u64::from(number(take(&mut rest, 4)?, 0)?);
    if size > MAX_UNPACKED {
        return Err(tr("a packed section is too large").into());
    }
    if take(&mut rest, 2)? != [KEY as u8, BLOCK as u8] {
        return Err(tr("a packed section is damaged").into());
    }
    let key = take(&mut rest, KEY)?;
    let vector = take(&mut rest, BLOCK)?;
    let repeat = take(&mut rest, 3)?;
    if !repeat.iter().eq(key.iter().take(2).chain(vector.iter().take(1))) {
        return Err(tr("a packed section is damaged").into());
    }
    let packed = decrypt(key, vector, rest)?;

    let mut plain = Vec::new();
    // One byte more than announced is enough to notice a wrong size.
    flate2::read::GzDecoder::new(packed.as_slice())
        .take(size + 1)
        .read_to_end(&mut plain)
        .map_err(|e| tr_fmt!("a packed section is not a gzip stream: {}", e))?;
    if plain.len() as u64 != size {
        return Err(tr("a packed section is damaged").into());
    }
    if !plain.starts_with(tag) {
        return Err(tr("a packed section is damaged").into());
    }
    Ok(plain.split_off(tag.len()))
}

/// AES-256 in CBC mode, PKCS#7 padding removed.
fn decrypt(key: &[u8], vector: &[u8], data: &[u8]) -> Result<Vec<u8>, String> {
    if data.is_empty() || !data.len().is_multiple_of(BLOCK) {
        return Err(tr("a packed section is damaged").into());
    }
    let cipher = Aes256::new_from_slice(key).map_err(|e| e.to_string())?;
    let mut plain = Vec::with_capacity(data.len());
    let mut previous = vector;
    for chunk in data.chunks_exact(BLOCK) {
        let mut block = Array::try_from(chunk).map_err(|_| tr("a packed section is damaged"))?;
        cipher.decrypt_block(&mut block);
        plain.extend(block.iter().zip(previous).map(|(a, b)| a ^ b));
        previous = chunk;
    }
    let pad = plain.last().copied().unwrap_or(0);
    let keep = plain.len().saturating_sub(usize::from(pad));
    let padding = plain.get(keep..).unwrap_or(&[]);
    if pad == 0 || usize::from(pad) > BLOCK || padding.iter().any(|b| *b != pad) {
        return Err(tr("a packed section is damaged").into());
    }
    plain.truncate(keep);
    Ok(plain)
}

#[cfg(test)]
mod tests;
