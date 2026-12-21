//! The time limits of tests: on work, or on how long a call or a thread takes. The test job of
//! a release build sets [`SKIP_VARIABLE`] (`ci.yml` on a tag), since its shared runners are
//! slow at times and a slow moment must not stop a release; every other run, locally and in
//! CI, checks them. A test checks a time with `elapsed < timing::limit(…)`, a comparison of
//! times with `timing::skipped() || …`.

use std::ffi::OsStr;
use std::time::Duration;

/// The environment variable that skips the time limits of tests: set and neither empty nor `0`.
pub const SKIP_VARIABLE: &str = "OPENECRAFT_SKIP_TIMING_TESTS";

/// Where the time limits are skipped, a test that waits in a loop still stops after this.
const HANG: Duration = Duration::from_secs(60);

/// Whether the time limits of tests are skipped in this run ([`SKIP_VARIABLE`]).
pub fn skipped() -> bool {
    skipped_by(std::env::var_os(SKIP_VARIABLE).as_deref())
}

/// [`skipped`] for the value of the variable.
pub fn skipped_by(value: Option<&OsStr>) -> bool {
    value.is_some_and(|v| !v.is_empty() && v != "0")
}

/// The time limit `limit` of a test, or a minute where they are skipped ([`skipped`]): only a
/// hang then fails it.
pub fn limit(limit: Duration) -> Duration {
    limit_in(limit, skipped())
}

/// [`limit`] for a run that skips the time limits or not.
pub fn limit_in(limit: Duration, skipped: bool) -> Duration {
    if skipped { limit.max(HANG) } else { limit }
}

#[cfg(test)]
mod tests;
