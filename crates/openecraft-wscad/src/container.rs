//! The container of the page files (`.wsELD` and the other page kinds) and symbol libraries (`.wsLIB`).
//!
//! Worked out from the files of three sample projects alone: 397 page and settings files, every one read. All
//! numbers are little endian.
//!
//! * 12 bytes of file head, then five table entries of 19 bytes each: used `u8`, index `u8`, kind `u8`, offset `u32`,
//!   length `u32`, zero `u64`.
//! * Entry 1 is the main content. Such a part is built as version (4), unpacked length (`u32`), key size `u8` = 32,
//!   IV size `u8` = 16, key (32), IV (16), three repeated bytes, cipher text up to the end.
//! * The cipher text is AES-256-CBC with PKCS#7 padding over one GZIP member, which unpacks to the same 4 version
//!   bytes followed by UTF-8 XML.

use std::io::Read;

use aes::cipher::{block_padding::Pkcs7, BlockModeDecrypt, KeyIvInit};
use openecraft_i18n::{tr, tr_fmt};

const MAGIC: [u8; 4] = [1, 2, 0, 0];
/// File head (12) plus five table entries of 19 bytes.
const HEADER_LEN: usize = 107;
const TABLE_START: usize = 12;
const ENTRY_LEN: usize = 19;
/// Index and kind of the table entry that holds the main content.
const MAIN_INDEX: u8 = 1;
const MAIN_KIND: u8 = 2;

const KEY_LEN: usize = 32;
const IV_LEN: usize = 16;
const KEY_START: usize = 10;
const IV_START: usize = KEY_START + KEY_LEN;
/// Three bytes between IV and cipher text repeat key[0], key[1] and iv[0].
const CIPHER_START: usize = IV_START + IV_LEN + 3;
const VERSION_LEN: usize = 4;

/// Upper limit for one unpacked content, far above any sample (below 10 MiB).
const MAX_UNPACKED: usize = 256 * 1024 * 1024;

/// Little endian `u32` at `at`, or `None` if it does not fit.
fn u32_at(data: &[u8], at: usize) -> Option<usize> {
    let bytes = data.get(at..at.checked_add(4)?)?;
    usize::try_from(u32::from_le_bytes(bytes.try_into().ok()?)).ok()
}

/// Tells whether `data` starts with the head of such a container.
///
/// Only the head is checked; a cut-off or damaged body is reported by [`content`].
pub fn is_container(data: &[u8]) -> bool {
    data.len() >= HEADER_LEN && data.starts_with(&MAGIC) && u32_at(data, 8) == Some(HEADER_LEN - 4)
}

/// Returns the bytes of the main part as named by the table.
fn main_part(data: &[u8]) -> Result<&[u8], String> {
    let start = TABLE_START + ENTRY_LEN * usize::from(MAIN_INDEX);
    let entry = data
        .get(start..start + ENTRY_LEN)
        .ok_or(tr("the file has no content"))?;
    if entry[..3] != [1, MAIN_INDEX, MAIN_KIND] {
        return Err(tr("the file has no content").into());
    }
    let offset = u32_at(entry, 3).ok_or(tr("a packed section is damaged"))?;
    let length = u32_at(entry, 7).ok_or(tr("a packed section is damaged"))?;
    let part = offset.checked_add(length).and_then(|end| data.get(offset..end));
    part.ok_or_else(|| tr_fmt!("section {} reaches beyond the end of the file", MAIN_INDEX))
}

/// Decrypts and unpacks one part and returns its text without the version bytes.
fn open_part(part: &[u8]) -> Result<String, String> {
    if part.len() < CIPHER_START {
        return Err(tr("a packed section is damaged").into());
    }
    let sizes = (usize::from(part[8]), usize::from(part[9]));
    if sizes != (KEY_LEN, IV_LEN) {
        return Err(tr("a packed section is damaged").into());
    }
    let unpacked_len = u32_at(part, VERSION_LEN).ok_or(tr("a packed section is damaged"))?;
    if unpacked_len > MAX_UNPACKED {
        return Err(tr("a packed section is too large").into());
    }

    let packed = cbc::Decryptor::<aes::Aes256>::new_from_slices(
        &part[KEY_START..IV_START],
        &part[IV_START..IV_START + IV_LEN],
    )
    .map_err(|_| tr("a packed section is damaged"))?
    .decrypt_padded_vec::<Pkcs7>(&part[CIPHER_START..])
    .map_err(|_| tr("a packed section is damaged"))?;

    // Read at most one byte more than announced, so memory stays bounded.
    let mut plain = Vec::new();
    flate2::read::GzDecoder::new(packed.as_slice())
        .take(unpacked_len as u64 + 1)
        .read_to_end(&mut plain)
        .map_err(|e| tr_fmt!("a packed section is not a gzip stream: {}", e))?;
    if plain.len() != unpacked_len {
        return Err(tr("a packed section is damaged").into());
    }
    if plain.get(..VERSION_LEN) != part.get(..VERSION_LEN) {
        return Err(tr("a packed section is damaged").into());
    }
    String::from_utf8(plain.split_off(VERSION_LEN)).map_err(|e| tr_fmt!("the content is not UTF-8: {}", e))
}

/// Returns the readable text (XML) of the main content of one container file.
pub fn content(data: &[u8]) -> Result<String, String> {
    if !is_container(data) {
        return Err(tr("not a WSCAD file").into());
    }
    open_part(main_part(data)?)
}

#[cfg(test)]
mod tests;
