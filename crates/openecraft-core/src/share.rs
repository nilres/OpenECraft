//! Share links: a project in the address of the web editor (`…/#project=<code>`), so
//! that a schematic posted in a forum, a chat or an e-mail opens with a click. No
//! server keeps it: the part of an address after `#` stays in the browser, and the
//! code is the project file itself, compressed (deflate) and written as URL-safe
//! base64 ([`code`], [`project`]). A part of the project that is a part of the
//! built-in library, as it comes, is written as its number alone and taken from the
//! library again: the parts are most of a small project file.
//!
//! A project of a project server is named in the address too, by its server and name
//! (`…/#wiring&server=/projects&open=1E62`, [`server_project_of`]): the editor opens it
//! there as a shared project, so that what is done in it is saved on the server.

use crate::model::Project;
use openecraft_i18n::tr;
use serde_json::Value;

/// The web editor of the project, for a link made where the editor is not a web page.
pub const PUBLIC_EDITOR: &str = "https://editor.openecraft.org/";

/// The name of the project in the part of the address after `#`.
pub const KEY: &str = "project";

/// The address of a project server in the part of an address after `#`.
pub const SERVER_KEY: &str = "server";

/// The name of a project on that server in the part of an address after `#`.
pub const OPEN_KEY: &str = "open";

/// Addresses longer than this are cut or refused by many chats, forums and mail
/// programs; a link that long still opens where it is pasted whole.
pub const LONG: usize = 8000;

/// What a link may hold, unpacked: far more than a schematic needs, far less than
/// what would stop a browser.
const MAX_UNPACKED: usize = 64 << 20;

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

fn encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 4 / 3 + 3);
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (i, b)| n | (u32::from(*b) << (16 - 8 * i)));
        for i in 0..=chunk.len() {
            out.push(ALPHABET[(n >> (18 - 6 * i) & 63) as usize] as char);
        }
    }
    out
}

fn decode(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let (mut n, mut bits) = (0u32, 0);
    for c in text.bytes() {
        let value = ALPHABET.iter().position(|a| *a == c)? as u32;
        n = n << 6 | value;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((n >> bits & 0xff) as u8);
        }
    }
    Some(out)
}

/// The part of the built-in library with the number `number`, as the project file has it.
fn builtin(db: &openecraft_parts::PartsDb, number: &str) -> Option<Value> {
    let part = db.get(number).cloned().or_else(|| crate::parts::catalog().iter().find(|p| p.number == number).cloned())?;
    // Through the text, as the project file writes it: `to_value` widens the f32 numbers.
    serde_json::from_str(&serde_json::to_string(&part).ok()?).ok()
}

/// The code of a project in a share link; an error for a project whose link could not be opened ([`Project::checked_json`]).
pub fn code(prj: &Project) -> Result<String, String> {
    let json = prj.checked_json()?;
    let Ok(mut value) = serde_json::from_str::<Value>(&json) else {
        return Ok(encode(&miniz_oxide::deflate::compress_to_vec(json.as_bytes(), 9)));
    };
    if let Some(parts) = value.get_mut("parts").and_then(Value::as_array_mut) {
        let db = openecraft_parts::PartsDb::default();
        for part in parts.iter_mut() {
            let number = part.get("number").and_then(Value::as_str).unwrap_or_default().to_string();
            if !number.is_empty() && builtin(&db, &number).as_ref() == Some(part) {
                *part = Value::String(number);
            }
        }
    }
    // Without the white space that makes the file readable.
    Ok(encode(&miniz_oxide::deflate::compress_to_vec(value.to_string().as_bytes(), 9)))
}

/// The project of a code of [`code`].
pub fn project(code: &str) -> Result<Project, String> {
    let refused = || tr("The link does not hold a project").to_string();
    let bytes = decode(code.trim()).ok_or_else(refused)?;
    let json = miniz_oxide::inflate::decompress_to_vec_with_limit(&bytes, MAX_UNPACKED).map_err(|_| refused())?;
    let mut value: Value = serde_json::from_slice(&json).map_err(|_| refused())?;
    if let Some(parts) = value.get_mut("parts").and_then(Value::as_array_mut) {
        let db = openecraft_parts::PartsDb::default();
        for part in parts.iter_mut() {
            if let Some(number) = part.as_str() {
                *part = builtin(&db, number).ok_or_else(refused)?;
            }
        }
    }
    crate::archive::convert(&value.to_string()).map(|(prj, _)| prj)
}

/// The share link of a project for the web editor at `editor` (an address, without
/// what follows `#`).
pub fn link(editor: &str, prj: &Project) -> Result<String, String> {
    let base = editor.split('#').next().unwrap_or(editor);
    Ok(format!("{base}#{KEY}={}", code(prj)?))
}

/// The code in the part of an address after `#` (`#project=…`, also beside other
/// parts: `#wiring&project=…`), with or without the `#`.
pub fn code_of(fragment: &str) -> Option<&str> {
    let fragment = fragment.rsplit_once('#').map_or(fragment, |(_, after)| after);
    fragment.split('&').find_map(|part| part.strip_prefix(KEY)?.strip_prefix('=')).filter(|code| !code.is_empty())
}

/// The value of `key` in the part of an address after `#` (`…#a&key=value`), percent-decoded;
/// None when it is missing, empty or not text.
fn value_of(fragment: &str, key: &str) -> Option<String> {
    let fragment = fragment.rsplit_once('#').map_or(fragment, |(_, after)| after);
    let raw = fragment.split('&').find_map(|part| part.strip_prefix(key)?.strip_prefix('='))?;
    let value = percent_decode(raw)?;
    let value = value.trim();
    (!value.is_empty()).then(|| value.to_string())
}

/// `%XX` escapes of an address part as text (`+` stays a plus, as in a fragment).
fn percent_decode(text: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.bytes();
    while let Some(b) = rest.next() {
        if b == b'%' {
            let hex = [rest.next()?, rest.next()?];
            // `from_str_radix` would take a sign (`%+1`).
            if !hex.iter().all(u8::is_ascii_hexdigit) {
                return None;
            }
            bytes.push(u8::from_str_radix(std::str::from_utf8(&hex).ok()?, 16).ok()?);
        } else {
            bytes.push(b);
        }
    }
    String::from_utf8(bytes).ok()
}

/// The server address and the project name of a link to a project of a project server
/// (`#server=<address>&open=<name>`, also beside other parts: `#wiring&server=…&open=…`),
/// with or without the `#`. Both are needed; the address is as written in the link (a
/// path of the editor's own site or a full address), the caller resolves it.
pub fn server_project_of(fragment: &str) -> Option<(String, String)> {
    Some((value_of(fragment, SERVER_KEY)?, value_of(fragment, OPEN_KEY)?))
}

/// The address of the project server of a link ([`server_project_of`]): a path of the
/// editor's own site (`/projects`), joined to `origin` (the site of the page,
/// `https://host`). Anything else is refused with the address, a full address too: a
/// link from anyone must not point the editor at a server of someone else, which would
/// get the user name and, after *Sign in…*, the password, and stay the remembered one.
pub fn server_address(server: &str, origin: &str) -> Result<String, String> {
    let server = server.trim();
    let origin = origin.trim().trim_end_matches('/');
    let site = origin.split_once("://").is_some_and(|(scheme, host)| matches!(scheme.to_ascii_lowercase().as_str(), "http" | "https") && !host.is_empty());
    let path = server.starts_with('/') && !server.starts_with("//") && !server.contains('\\') && !server.chars().any(char::is_control);
    if site && path { Ok(format!("{origin}{server}")) } else { Err(server.to_string()) }
}

#[cfg(test)]
mod tests;
