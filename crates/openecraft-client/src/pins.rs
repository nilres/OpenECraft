//! Certificates trusted on first use: the SHA-256 fingerprint of a server's certificate
//! kept per address (`https://host:port`) when the user compared its short code with the
//! one the server printed at start. A request to a pinned address takes the certificate
//! of the pin even when no certification authority signed it; a changed certificate is
//! refused, showing the old and the new code. The applications keep the pins in their
//! settings ([`set_all`], [`all`]), the command line in a file ([`use_file`]). The
//! requests themselves are checked by [`crate::pinned`] (not in the browser, which checks
//! certificates itself).

use openecraft_i18n::tr_fmt;
use openecraft_parts::certificate::{matches, short_code};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

/// Address → fingerprint.
pub type Pins = BTreeMap<String, String>;

static PINS: Mutex<Pins> = Mutex::new(BTreeMap::new());
static FILE: Mutex<Option<PathBuf>> = Mutex::new(None);
/// Codes trusted without asking (`--trust`, `OPENECRAFT_TRUST`).
static ACCEPTED: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// First connections waiting for the user's answer.
static PENDING: Mutex<Vec<Refusal>> = Mutex::new(Vec::new());
static COMMAND_LINE: AtomicBool = AtomicBool::new(false);
/// The tests that change the pins take turns.
#[cfg(test)]
pub(crate) static TEST_LOCK: Mutex<()> = Mutex::new(());

pub(crate) fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The address a pin is kept under: scheme, host and port of `url`.
pub fn origin(url: &str) -> Option<String> {
    url::Url::parse(url.trim()).ok().filter(|u| u.has_host()).map(|u| u.origin().ascii_serialization())
}

/// Replaces all pins (the settings of an application at its start).
pub fn set_all(pins: Pins) {
    *lock(&PINS) = pins;
}

/// All pins, to be stored.
pub fn all() -> Pins {
    lock(&PINS).clone()
}

/// The fingerprint trusted for `origin`.
pub fn get(origin: &str) -> Option<String> {
    lock(&PINS).get(origin).cloned()
}

/// Trusts the certificate `fingerprint` for `origin` from now on.
pub fn trust(origin: &str, fingerprint: &str) {
    lock(&PINS).insert(origin.to_string(), fingerprint.to_string());
    lock(&PENDING).retain(|r| r.origin != origin);
    write_file();
}

/// Forgets the pin of `origin`: its next connection is a first one again.
pub fn remove(origin: &str) {
    lock(&PINS).remove(origin);
    write_file();
}

/// Keeps the pins in `path` (JSON), read now and written at every change.
pub fn use_file(path: PathBuf) -> Result<(), String> {
    let pins = match std::fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Pins::new(),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    set_all(pins);
    *lock(&FILE) = Some(path);
    Ok(())
}

fn write_file() {
    let Some(path) = lock(&FILE).clone() else { return };
    let text = serde_json::to_string_pretty(&all()).unwrap_or_default();
    if let Err(e) = path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|_| std::fs::write(&path, text)) {
        eprintln!("{}: {e}", path.display());
    }
}

/// Trusts the certificate with this short code (or whole fingerprint) wherever it is
/// shown: `--trust` and `OPENECRAFT_TRUST` of the command line.
pub fn accept(code: &str) {
    lock(&ACCEPTED).push(code.trim().to_string());
}

/// Whether a code given by [`accept`] names `fingerprint`.
pub fn accepted(fingerprint: &str) -> bool {
    lock(&ACCEPTED).iter().any(|c| matches(c, fingerprint))
}

/// The refusals tell how to trust a certificate on the command line (`--trust`) instead
/// of in a dialog.
pub fn set_command_line() {
    COMMAND_LINE.store(true, Ordering::Relaxed);
}

/// A certificate no certification authority signed and no pin trusts.
#[derive(Debug, Clone, PartialEq)]
pub struct Refusal {
    pub origin: String,
    pub fingerprint: String,
    /// The fingerprint trusted before (the certificate changed).
    pub trusted: Option<String>,
}

impl Refusal {
    /// The short code of the refused certificate.
    pub fn code(&self) -> String {
        short_code(&self.fingerprint)
    }

    /// Why the request was not sent and how to trust the certificate.
    pub fn message(&self) -> String {
        let code = self.code();
        match (&self.trusted, COMMAND_LINE.load(Ordering::Relaxed)) {
            (None, false) => tr_fmt!("First connection to {}. Certificate code {}. Compare it with the code the server printed at start.", self.origin, code),
            (None, true) => tr_fmt!("First connection to {}. Certificate code {}. Compare it with the code the server printed at start; if they are equal, run again with --trust {} (or set OPENECRAFT_TRUST).", self.origin, code, code),
            (Some(old), false) => tr_fmt!("The certificate of {} has changed: code {}, trusted was {}. Nothing was sent. If the server has a new certificate, remove the old one under Advanced › Trusted certificates and connect again.", self.origin, code, short_code(old)),
            (Some(old), true) => tr_fmt!("The certificate of {} has changed: code {}, trusted was {}. Nothing was sent. If the server has a new certificate, run again with --trust {}.", self.origin, code, short_code(old), code),
        }
    }
}

/// The refusal of the certificate `fingerprint` of `origin`, with its message. A first
/// connection waits for the user's answer ([`pending`]) in the applications.
pub fn refuse(origin: &str, fingerprint: &str) -> Refusal {
    let refusal = Refusal { origin: origin.to_string(), fingerprint: fingerprint.to_string(), trusted: get(origin) };
    if refusal.trusted.is_none() && !COMMAND_LINE.load(Ordering::Relaxed) {
        let mut pending = lock(&PENDING);
        pending.retain(|r| r.origin != origin);
        pending.push(refusal.clone());
    }
    refusal
}

/// The first connection the user is to answer next (Trust: [`trust`], Cancel: [`dismiss`]).
pub fn pending() -> Option<Refusal> {
    lock(&PENDING).first().cloned()
}

/// Drops the question about `origin` without trusting it.
pub fn dismiss(origin: &str) {
    lock(&PENDING).retain(|r| r.origin != origin);
}

#[cfg(test)]
mod tests;
