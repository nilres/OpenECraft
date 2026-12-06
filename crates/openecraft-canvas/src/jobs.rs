//! Work of the editor that would hold up the window (exports, imports of large files, the
//! layout of the 3D view) runs beside it as a job of `openecraft-jobs`: [`Job::start`]
//! starts it on another thread (the browser has none and runs the work at once), the
//! window repaints when it reports or ends, and [`Job::take`] gives the result. A job
//! started with [`Job::start_with`] checks for a cancel, reports progress and partial results and stops at its
//! next check once cancelled (`Job::cancel`). No UI code beyond the repaint; `App` keeps
//! the jobs and applies the results.

use openecraft_jobs::{Handle, Runner};
pub use openecraft_jobs::{Cancelled, Ctx, Outcome, Progress};

/// The runner of the editor: the thread of `openecraft_ui::io::background` and a repaint
/// of `ctx` for every report.
pub fn runner(ctx: &egui::Context) -> Runner {
    let ctx = ctx.clone();
    Runner::new(openecraft_ui::io::background, move || ctx.request_repaint())
}

/// A result being worked out beside the window.
pub struct Job<T, P = ()> {
    handle: Handle<T, P>,
    /// Whether the work checks for a cancel; the window offers Cancel only then.
    pub cancellable: bool,
}

impl<T, P> std::ops::Deref for Job<T, P> {
    type Target = Handle<T, P>;
    fn deref(&self) -> &Handle<T, P> {
        &self.handle
    }
}

impl<T: Send + 'static> Job<T> {
    /// Starts `work`; `ctx` repaints when it is done.
    pub fn start(label: String, ctx: &egui::Context, work: impl FnOnce() -> T + Send + 'static) -> Job<T> {
        let mut job = Job::start_with(label, ctx, move |_: &Ctx| work());
        job.cancellable = false;
        job
    }
}

impl<T: Send + 'static, P: Send + 'static> Job<T, P> {
    /// Starts `work`, which reports to its [`Ctx`]; `ctx` repaints for every report.
    pub fn start_with(label: String, ctx: &egui::Context, work: impl FnOnce(&Ctx<P>) -> T + Send + 'static) -> Job<T, P> {
        Job { handle: runner(ctx).start(label, work), cancellable: true }
    }
}

impl<T, P> Job<T, P> {
    /// The result once the work is done; an error if it failed (panicked), an empty one
    /// if it was cancelled.
    pub fn take(&self) -> Option<Result<T, String>> {
        Some(match self.handle.take()? {
            Outcome::Done(v) => Ok(v),
            Outcome::Cancelled => Err(String::new()),
            Outcome::Failed(e) => Err(e),
        })
    }

    /// How the work ended, once it is over.
    pub fn take_outcome(&self) -> Option<Outcome<T>> {
        self.handle.take()
    }
}

#[cfg(test)]
mod tests;
