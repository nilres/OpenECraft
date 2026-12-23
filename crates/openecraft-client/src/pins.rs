//! Certificates trusted on first use: the SHA-256 fingerprint of a server's certificate
//! kept per address (`https://host:port`) when the user compared its short code with the
//! one the server printed at start. A request to a pinned address takes the certificate
//! of the pin even when no certification authority signed it; a changed certificate is
//! refused, showing the old and the new code. The requests themselves are checked by
//! [`crate::pinned`] (not in the browser, which checks certificates itself).
//!
//! Only servers the user named take part ([`server`]). The public services built into the
//! programs need a certificate of a public authority, as everything else does.
//!
//! The editor, the parts manager and the command line share one file ([`install`]); every
//! change reads it again under a lock, so that no program undoes a change of another.

use openecraft_i18n::{tr, tr_fmt};
use openecraft_parts::certificate::{matches, short_code};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Address → fingerprint.
pub type Pins = BTreeMap<String, String>;

/// The addresses built into the programs: never asked about, even when typed in.
const PUBLIC: [&str; 4] = [openecraft_parts::api::PUBLIC_URL, crate::eplan::EPLAN_URL, "https://api.github.com", "https://github.com"];

struct State {
    pins: Pins,
    /// Where the pins are kept; without it they last until the program ends.
    file: Option<PathBuf>,
    /// Why the file could not be read or written.
    trouble: Option<String>,
    /// The addresses of the servers the user named.
    servers: BTreeSet<String>,
    /// Codes trusted without asking, each with the addresses it counts for.
    accepted: Vec<(String, Vec<String>)>,
    /// First connections waiting for the user's answer.
    waiting: Vec<Refusal>,
    /// Address and fingerprint of the questions answered with Cancel.
    declined: Vec<(String, String)>,
    command_line: bool,
}

static STATE: Mutex<State> = Mutex::new(State {
    pins: BTreeMap::new(),
    file: None,
    trouble: None,
    servers: BTreeSet::new(),
    accepted: Vec::new(),
    waiting: Vec::new(),
    declined: Vec::new(),
    command_line: false,
});
/// The tests that change the pins take turns.
#[cfg(test)]
pub(crate) static TEST_LOCK: Mutex<()> = Mutex::new(());

pub(crate) fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl State {
    /// Takes over what other programs wrote. A file that cannot be read changes nothing.
    fn read_again(&mut self) {
        if let Some(Ok(pins)) = self.file.as_deref().map(read) {
            self.pins = pins;
        }
    }

    /// Applies one change to the pins, in the file too.
    fn change(&mut self, change: impl Fn(&mut Pins)) {
        match self.file.as_deref().map(|path| rewrite(path, &change)) {
            Some(Ok(pins)) => self.pins = pins,
            failed => {
                change(&mut self.pins);
                if let Some(Err(e)) = failed {
                    eprintln!("{e}");
                    self.trouble = Some(e);
                    // The change holds at least until the program ends.
                    self.file = None;
                }
            }
        }
    }
}

fn read(path: &Path) -> Result<Pins, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Pins::new()),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// Reads the file, applies `change` and puts the new file in its place, all while other
/// programs wait.
fn rewrite(path: &Path, change: impl Fn(&mut Pins)) -> Result<Pins, String> {
    let failed = |e: std::io::Error| format!("{}: {e}", path.display());
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(failed)?;
    }
    let turn = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(path.with_extension("lock")).map_err(failed)?;
    turn.lock().map_err(failed)?;
    let mut pins = read(path)?;
    change(&mut pins);
    let new = path.with_extension("new");
    std::fs::write(&new, serde_json::to_string_pretty(&pins).unwrap_or_default()).and_then(|()| std::fs::rename(&new, path)).map_err(failed)?;
    Ok(pins)
}

/// The address a pin is kept under: scheme, host and port of `url`.
pub fn origin(url: &str) -> Option<String> {
    url::Url::parse(url.trim()).ok().filter(|u| u.has_host()).map(|u| u.origin().ascii_serialization())
}

/// Keeps the pins in `trusted-certificates.json` of the data folder, which the programs
/// of this user share (at the start of a program).
pub fn install() {
    if let Some(folder) = crate::places::data_dir("OpenECraft") {
        use_file(folder.join("trusted-certificates.json"));
    }
}

/// Keeps the pins in `path` (JSON). A damaged file is left as it is: its pins do not
/// count and new ones last until the program ends.
fn use_file(path: PathBuf) {
    let mut state = lock(&STATE);
    match read(&path) {
        Ok(pins) => {
            state.pins = pins;
            state.file = Some(path);
            state.trouble = None;
        }
        Err(e) => {
            eprintln!("{e}");
            state.pins = Pins::new();
            state.file = None;
            state.trouble = Some(e);
        }
    }
}

/// Why the pins are not kept, if so.
pub fn trouble() -> Option<String> {
    lock(&STATE).trouble.clone()
}

/// The user named the server at `url`: its certificate may be asked about and pinned.
pub fn server(url: &str) {
    if let Some(origin) = origin(url).filter(|o| o.starts_with("https://") && !PUBLIC.iter().any(|p| self::origin(p).as_ref() == Some(o))) {
        lock(&STATE).servers.insert(origin);
    }
}

/// The user connects to `url` on purpose: a question answered with Cancel is asked again.
pub fn connect_again(url: &str) {
    if let Some(origin) = origin(url) {
        lock(&STATE).declined.retain(|(o, _)| *o != origin);
    }
}

/// All pins.
pub fn all() -> Pins {
    lock(&STATE).pins.clone()
}

/// The fingerprint trusted for `origin`.
pub fn get(origin: &str) -> Option<String> {
    lock(&STATE).pins.get(origin).cloned()
}

/// Trusts the certificate `fingerprint` for `origin` from now on.
pub fn trust(origin: &str, fingerprint: &str) {
    let mut state = lock(&STATE);
    state.change(|pins| {
        pins.insert(origin.to_string(), fingerprint.to_string());
    });
    state.waiting.retain(|r| r.origin != origin);
}

/// Forgets the pin of `origin`: its next connection is a first one again.
pub fn remove(origin: &str) {
    lock(&STATE).change(|pins| {
        pins.remove(origin);
    });
}

/// Trusts the certificate with this short code (or whole fingerprint) at the addresses of
/// `servers` only: `--trust` and `OPENECRAFT_TRUST` of the command line.
pub fn accept(code: &str, servers: &[String]) {
    let origins = servers.iter().filter_map(|s| origin(s)).collect();
    lock(&STATE).accepted.push((code.trim().to_string(), origins));
}

/// The refusals tell how to trust a certificate on the command line (`--trust`) instead
/// of in a dialog.
pub fn set_command_line() {
    lock(&STATE).command_line = true;
}

/// What the pins say about a certificate no public authority vouches for.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(not(feature = "pinning"), allow(dead_code))]
pub(crate) enum Verdict {
    /// Not a server the user named: refused without a question.
    NotAsked,
    Unknown,
    /// Trusted by the pin of the address or, if that is another one or none, by a code
    /// given beforehand; the pin at this moment.
    Trusted(Option<String>),
}

#[cfg_attr(not(feature = "pinning"), allow(dead_code))]
pub(crate) fn verdict(origin: &str, fingerprint: &str) -> Verdict {
    let mut state = lock(&STATE);
    if !state.servers.contains(origin) {
        return Verdict::NotAsked;
    }
    state.read_again();
    let pin = state.pins.get(origin).cloned();
    let accepted = || state.accepted.iter().any(|(code, origins)| origins.iter().any(|o| o == origin) && matches(code, fingerprint));
    if pin.as_deref() == Some(fingerprint) || accepted() { Verdict::Trusted(pin) } else { Verdict::Unknown }
}

/// The handshake with a certificate trusted by [`verdict`] is done: keeps the pin of a
/// code given beforehand. `false` if the pin (then `before`) was removed or replaced
/// meanwhile: the certificate is no longer trusted.
#[cfg_attr(not(feature = "pinning"), allow(dead_code))]
pub(crate) fn confirm(origin: &str, fingerprint: &str, before: &Option<String>) -> bool {
    let mut state = lock(&STATE);
    state.read_again();
    if state.pins.get(origin) != before.as_ref() {
        return state.pins.get(origin).map(String::as_str) == Some(fingerprint);
    }
    if before.as_deref() != Some(fingerprint) {
        state.change(|pins| {
            if pins.get(origin) == before.as_ref() {
                pins.insert(origin.to_string(), fingerprint.to_string());
            }
        });
    }
    state.pins.get(origin).map(String::as_str) == Some(fingerprint)
}

/// Why no public authority vouches for a certificate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Reason {
    SelfSigned,
    /// Issued by an authority that is not public, e.g. a company's own.
    OtherAuthority,
    /// A public authority issued it, but not for this address.
    OtherName,
}

/// A certificate no public authority vouches for and no pin trusts.
#[derive(Debug, Clone, PartialEq)]
pub struct Refusal {
    pub origin: String,
    pub fingerprint: String,
    /// The fingerprint trusted before (the certificate changed).
    pub trusted: Option<String>,
    pub reason: Reason,
    command_line: bool,
}

impl Refusal {
    /// The short code of the refused certificate.
    pub fn code(&self) -> String {
        short_code(&self.fingerprint)
    }

    /// Why the request was not sent and how to trust the certificate.
    pub fn message(&self) -> String {
        let code = self.code();
        let what = match (&self.trusted, self.command_line) {
            (None, false) => tr_fmt!("First connection to {}. Certificate code {}. Compare it with the code the server printed at start.", self.origin, code),
            (None, true) => tr_fmt!("First connection to {}. Certificate code {}. Compare it with the code the server printed at start; if they are equal, run again with --trust {} (or set OPENECRAFT_TRUST), with this server named by --server, --project-server or OPENECRAFT_VAULT_URL.", self.origin, code, code),
            (Some(old), false) => tr_fmt!("The certificate of {} has changed: code {}, trusted was {}. Nothing was sent. If the server has a new certificate, remove the old one under Advanced › Trusted certificates and connect again.", self.origin, code, short_code(old)),
            (Some(old), true) => tr_fmt!("The certificate of {} has changed: code {}, trusted was {}. Nothing was sent. If the server has a new certificate, run again with --trust {}, with this server named by --server, --project-server or OPENECRAFT_VAULT_URL.", self.origin, code, short_code(old), code),
        };
        match self.reason {
            Reason::SelfSigned => what,
            Reason::OtherAuthority => format!("{what} {}", tr("The certificate was issued by an authority that is not one of the public ones.")),
            Reason::OtherName => format!("{what} {}", tr("The certificate was issued for another name, not for this address.")),
        }
    }
}

/// The refusal of the certificate `fingerprint` of `origin`, with its message. A first
/// connection waits for the user's answer ([`pending`]) in the applications, unless a
/// question about the address waits already (the user may be comparing its code) or this
/// one was answered with Cancel.
pub fn refuse(origin: &str, fingerprint: &str, reason: Reason) -> Refusal {
    let mut state = lock(&STATE);
    state.read_again();
    let trusted = state.pins.get(origin).cloned();
    let asked = state.waiting.iter().any(|r| r.origin == origin) || state.declined.iter().any(|(o, f)| o == origin && f == fingerprint);
    let refusal = Refusal {
        origin: origin.to_string(),
        fingerprint: fingerprint.to_string(),
        trusted: trusted.clone().filter(|t| t != fingerprint),
        reason,
        command_line: state.command_line,
    };
    if trusted.is_none() && !asked && !state.command_line {
        state.waiting.push(refusal.clone());
    }
    refusal
}

/// The first connection the user is to answer next ([`answer`]).
pub fn pending() -> Option<Refusal> {
    lock(&STATE).waiting.first().cloned()
}

/// The user's answer to the question `asked` as it was shown: Trust pins exactly its
/// certificate, unless the address got a pin meanwhile (in another window); Cancel is
/// remembered until the program ends or [`connect_again`].
pub fn answer(asked: &Refusal, trust: bool) {
    let mut state = lock(&STATE);
    state.waiting.retain(|r| r.origin != asked.origin);
    if trust {
        state.change(|pins| {
            pins.entry(asked.origin.clone()).or_insert_with(|| asked.fingerprint.clone());
        });
    } else {
        state.declined.push((asked.origin.clone(), asked.fingerprint.clone()));
    }
}

#[cfg(test)]
mod tests;
