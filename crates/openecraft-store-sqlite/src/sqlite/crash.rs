//! Fault points of the crash test (test builds only): the writer thread of a child
//! process calls `std::process::abort()` at the point `OECDB_ABORT` names.
//! `OECDB_ABORT=<point>:<n>` aborts at `<point>` of the `<n>`th database write of the process.

use std::sync::atomic::{AtomicUsize, Ordering};

static WRITES: AtomicUsize = AtomicUsize::new(0);

/// Counts a database write; call it once at the start of a write.
pub fn begin() {
    WRITES.fetch_add(1, Ordering::SeqCst);
}

/// Aborts the process when the environment asks for this point in this write.
pub fn point(name: &str) {
    let Ok(want) = std::env::var("OECDB_ABORT") else { return };
    if want == format!("{name}:{}", WRITES.load(Ordering::SeqCst)) {
        eprintln!("abort {name}");
        std::process::abort();
    }
}

#[cfg(test)]
mod tests;
