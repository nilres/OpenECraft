//! The setting Require encryption, on by default: requests over plain `http://` go only
//! to this computer (`localhost`, `127.0.0.1`, `::1`); every other server is reached over
//! `https://`. Switched off under Advanced in the settings of the applications, and in
//! the command line with `OPENECRAFT_REQUIRE_ENCRYPTION=false`, for tests and closed
//! lab networks.

use openecraft_i18n::tr_fmt;
use std::sync::atomic::{AtomicBool, Ordering};

static OFF: AtomicBool = AtomicBool::new(false);

/// Switches Require encryption on or off (for every request of the application).
pub fn set_required(on: bool) {
    OFF.store(!on, Ordering::Relaxed);
}

/// Whether Require encryption is on.
pub fn required() -> bool {
    !OFF.load(Ordering::Relaxed)
}

/// Whether a request to `url` would travel unencrypted to another computer.
pub fn unencrypted(url: &str) -> bool {
    let Ok(url) = url::Url::parse(url.trim()) else { return false };
    url.scheme() == "http"
        && match url.host() {
            Some(url::Host::Domain(name)) => !name.eq_ignore_ascii_case("localhost"),
            Some(url::Host::Ipv4(ip)) => !ip.is_loopback(),
            Some(url::Host::Ipv6(ip)) => !ip.is_loopback(),
            None => false,
        }
}

/// The message why a request to `url` is not sent, if Require encryption refuses it.
pub fn refused(url: &str) -> Option<String> {
    refusal(required(), url)
}

fn refusal(required: bool, url: &str) -> Option<String> {
    (required && unencrypted(url)).then(|| {
        tr_fmt!("{} is not encrypted: use its https:// address. While Require encryption is on (Advanced), plain http:// only goes to this computer.", origin(url))
    })
}

fn origin(url: &str) -> String {
    url::Url::parse(url.trim()).map_or_else(|_| url.to_string(), |u| u.origin().ascii_serialization())
}

#[cfg(test)]
mod tests;
