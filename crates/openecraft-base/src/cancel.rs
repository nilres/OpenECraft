//! The cancel of the run a check belongs to, for a check that takes long: one that goes through a whole project, or waits
//! for a plugin in the sandbox. The functions of checks take no such argument; the run hands it over here, also to the
//! threads the check spreads its work over ([`crate::parallel`]).
//!
//! A loop that asks [`cancelled`] and ends early gives half a result. That is no harm: who asked was told so ([`seen`]),
//! and the run then drops the result of the whole check. So what is kept beyond the check, such as the table of a report,
//! is made [`uncancelled`].

use std::cell::Cell;

type Asked = *const (dyn Fn() -> bool + Sync);

thread_local! {
    static CANCELLED: Cell<Option<Asked>> = const { Cell::new(None) };
    /// A check asked and was told that the run is cancelled: its result is none.
    static SEEN: Cell<bool> = const { Cell::new(false) };
}

/// Puts back what was there before, also after a panic.
struct Restore(Option<Asked>, bool);

impl Drop for Restore {
    fn drop(&mut self) {
        CANCELLED.set(self.0);
        SEEN.set(self.1);
    }
}

/// Runs `f`, in which [`cancelled`] asks `ask`. True beside the result when it was told yes: the result is not to be used.
pub fn until<R>(ask: &(dyn Fn() -> bool + Sync), f: impl FnOnce() -> R) -> (R, bool) {
    let ask: *const (dyn Fn() -> bool + Sync + '_) = ask;
    // SAFETY: only the lifetime changes. `cancelled` uses the pointer while `f` runs, which `ask` outlives; `Restore` removes it.
    let ask = unsafe { std::mem::transmute::<*const (dyn Fn() -> bool + Sync + '_), Asked>(ask) };
    let _restore = Restore(CANCELLED.replace(Some(ask)), SEEN.replace(false));
    let result = f();
    (result, SEEN.get())
}

/// Runs `f` as if outside of a run: in it [`cancelled`] never says yes. For a result that is kept for others than the check
/// that asked for it, which must be whole. What the check itself was told stays as it was.
pub fn uncancelled<R>(f: impl FnOnce() -> R) -> R {
    let _restore = Restore(CANCELLED.replace(None), SEEN.replace(false));
    f()
}

/// Whether the run this thread works for is cancelled; never outside of [`until`].
pub fn cancelled() -> bool {
    // SAFETY: set by `until` from a reference that lives until it removes the pointer again.
    let yes = CANCELLED.get().is_some_and(|ask| unsafe { (*ask)() });
    if yes {
        SEEN.set(true);
    }
    yes
}

/// Whether [`cancelled`] said yes in this run, on this thread or one that worked for it.
pub fn seen() -> bool {
    SEEN.get()
}

/// The run of a thread, for the threads that work for it.
#[derive(Clone, Copy)]
pub(crate) struct Handed(Option<Asked>);

// SAFETY: what the pointer names is `Sync`, so any thread may call it; how long it lives is up to `Handed::run`.
unsafe impl Send for Handed {}
unsafe impl Sync for Handed {}

/// The run this thread works for.
pub(crate) fn hand_over() -> Handed {
    Handed(CANCELLED.get())
}

impl Handed {
    /// Runs `f` on another thread as part of the run handed over; true beside the result as in [`until`].
    ///
    /// # Safety
    /// The thread that called [`hand_over`] must wait for this to end before it goes on.
    pub(crate) unsafe fn run<R>(self, f: impl FnOnce() -> R) -> (R, bool) {
        let _restore = Restore(CANCELLED.replace(self.0), SEEN.replace(false));
        let result = f();
        (result, SEEN.get())
    }
}

/// Notes on the thread that handed its run over what the others were told.
pub(crate) fn told(seen: bool) {
    if seen {
        SEEN.set(true);
    }
}

#[cfg(test)]
mod tests;
