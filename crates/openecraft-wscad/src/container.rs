//! The container of the page files (`.wsELD` and the other page kinds) and symbol libraries (`.wsLIB`).
//!
//! 4 bytes of signature, 4 of version, 4 unknown, then five entries of 19 bytes: used, index, kind, offset and
//! length (u32). The content (kind 2) and the information (kind 5) are packed: version, unpacked length, the
//! lengths of key and IV, key and IV themselves, 3 check bytes, then a gzip stream in AES-CBC. The key stands in
//! front of the data it packs. Unpacked: 4 bytes of version and XML in UTF-8.

use openecraft_i18n::{tr, tr_fmt};
use aes::cipher::{BlockCipherDecrypt, KeyInit};
use std::io::Read;

const SIGNATURE: [u8; 4] = [1, 2, 0, 0];
const ENTRIES: usize = 12;
const ENTRY: usize = 19;
/// The kind of the section with the page or library.
pub const CONTENT: u8 = 2;
const INFO: u8 = 5;
/// Protects from a section that unpacks to more than any page holds.
const MAX_UNPACKED: u64 = 256 << 20;

/// Whether `data` starts like a container and has room for its table.
pub fn is_container(data: &[u8]) -> bool {
    data.len() >= ENTRIES + ENTRY && data.starts_with(&SIGNATURE)
}

/// The used sections: kind and the bytes in the file, an error when one reaches beyond its end.
fn sections(data: &[u8]) -> Result<Vec<(u8, &[u8])>, String> {
    if !is_container(data) {
        return Err(tr("not a WSCAD file").into());
    }
    let u32_at = |e: &[u8], i: usize| u32::from_le_bytes([e[i], e[i + 1], e[i + 2], e[i + 3]]) as usize;
    let used = data[ENTRIES..].chunks_exact(ENTRY).take(5).filter(|e| e[0] != 0);
    used.map(|e| {
        let at = u32_at(e, 3);
        let bytes = at.checked_add(u32_at(e, 7)).and_then(|end| data.get(at..end));
        bytes.map(|b| (e[2], b)).ok_or_else(|| tr_fmt!("section {} reaches beyond the end of the file", e[2]))
    })
    .collect()
}

/// The section of `kind`, unpacked where it is packed; `None` when the file has none.
pub fn section(data: &[u8], kind: u8) -> Result<Option<Vec<u8>>, String> {
    let found = sections(data)?.into_iter().rev().find(|(k, _)| *k == kind);
    found.map(|(_, bytes)| if matches!(kind, CONTENT | INFO) { unpack(bytes) } else { Ok(bytes.to_vec()) }).transpose()
}

/// The XML text of the page or library.
pub fn content(data: &[u8]) -> Result<String, String> {
    let bytes = section(data, CONTENT)?.ok_or(tr("the file has no content"))?;
    let text = bytes.get(4..).ok_or(tr("the content is too short"))?;
    String::from_utf8(text.to_vec()).map_err(|e| tr_fmt!("the content is not UTF-8: {}", e))
}

fn unpack(section: &[u8]) -> Result<Vec<u8>, String> {
    const SHORT: &str = "a packed section is too short";
    let (Some(&key), Some(&iv)) = (section.get(8), section.get(9)) else { return Err(SHORT.into()) };
    let iv_at = 10 + key as usize;
    let end = iv_at + iv as usize;
    let (Some(key), Some(iv), Some(data)) = (section.get(10..iv_at), section.get(iv_at..end), section.get(end + 3..)) else { return Err(SHORT.into()) };
    let packed = decrypt(key, iv, data)?;
    let mut out = Vec::new();
    flate2::read::GzDecoder::new(packed.as_slice()).take(MAX_UNPACKED + 1).read_to_end(&mut out).map_err(|e| tr_fmt!("a packed section is not a gzip stream: {}", e))?;
    if out.len() as u64 > MAX_UNPACKED {
        return Err(tr("a packed section is too large").into());
    }
    Ok(out)
}

/// AES in CBC mode with PKCS #7 padding.
fn decrypt(key: &[u8], iv: &[u8], data: &[u8]) -> Result<Vec<u8>, String> {
    match key.len() {
        16 => cbc::<aes::Aes128>(key, iv, data),
        24 => cbc::<aes::Aes192>(key, iv, data),
        32 => cbc::<aes::Aes256>(key, iv, data),
        n => Err(tr_fmt!("a key of {} bytes", n)),
    }
}

fn cbc<C: KeyInit + BlockCipherDecrypt>(key: &[u8], iv: &[u8], data: &[u8]) -> Result<Vec<u8>, String> {
    let cipher = C::new_from_slice(key).map_err(|e| e.to_string())?;
    if iv.len() != 16 || data.is_empty() || !data.len().is_multiple_of(16) {
        return Err(tr("a packed section is damaged").into());
    }
    let mut out = data.to_vec();
    let mut before = iv;
    for (block, packed) in out.chunks_exact_mut(16).zip(data.chunks_exact(16)) {
        cipher.decrypt_block(block.try_into().map_err(|_| tr("a packed section is damaged"))?);
        block.iter_mut().zip(before).for_each(|(b, x)| *b ^= x);
        before = packed;
    }
    let pad = out[out.len() - 1] as usize;
    if pad == 0 || pad > 16 || out[out.len() - pad..].iter().any(|b| *b as usize != pad) {
        return Err(tr("a packed section is damaged").into());
    }
    out.truncate(out.len() - pad);
    Ok(out)
}

#[cfg(test)]
mod tests;
