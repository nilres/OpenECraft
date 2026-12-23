//! How the certificates of the servers are shown and compared: the SHA-256 fingerprint
//! as browsers show it and its short code (`AB12-CD34-EF56-7890-1122-3344`), which the servers
//! print at start and the clients show at the first connection.

/// A SHA-256 digest as upper case hex pairs joined by colons.
pub fn fingerprint(digest: &[u8]) -> String {
    digest.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(":")
}

/// The first 12 bytes of a [`fingerprint`] in six groups (`AB12-CD34-EF56-7890-1122-3344`):
/// short enough to read out on the phone, long enough that nobody can make another
/// certificate with the same code.
pub fn short_code(fingerprint: &str) -> String {
    let hex: String = fingerprint.chars().filter(|c| c.is_ascii_hexdigit()).take(24).collect();
    hex.as_bytes().chunks(4).map(|c| String::from_utf8_lossy(c).into_owned()).collect::<Vec<_>>().join("-").to_ascii_uppercase()
}

/// Whether `code` (a short code or a whole fingerprint, in any case, with or without
/// separators) names the certificate of `fingerprint`; less than a short code names none.
pub fn matches(code: &str, fingerprint: &str) -> bool {
    let hex = |s: &str| s.chars().filter(|c| c.is_ascii_hexdigit()).collect::<String>().to_ascii_uppercase();
    let (code, fingerprint) = (hex(code), hex(fingerprint));
    code.len() >= 24 && fingerprint.starts_with(&code)
}

#[cfg(test)]
mod tests;
