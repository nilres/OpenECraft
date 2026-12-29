//! The report tables the window asks for by itself with every analysis ([`super::reports_drawn`]), roadmap 1.2.
//!
//! Where the analysis is built beside the window it is shown as soon as it is there, and a job after it makes the tables
//! ([`Making`]), several at the same time on the threads of the machine. Each is put into the analysis shown once it is
//! ready; until then the window draws the last one ([`Session::draw_analysis`]) and nothing takes that for the table of
//! the project as it is now ([`Session::report_current`], [`Session::reports_ready`]). What belongs to the end of a build
//! and reads the tables, the pages of the report blocks that follow the project, waits for the last of them, and so do the
//! checks ([`ToCheck`]), which would take the threads and the memory from them. A newer revision cancels the job and drops the
//! checks that wait; the build of that revision brings its own. Where no table changes there is no job ([`Drawn::Kept`]).

use super::{Session, Snapshot3};
use openecraft_api::{Check, Plugins, Report};
use openecraft_core::analysis::{par_map, Analysis, Issue, MadeReport};
use openecraft_core::model::{Project, ReportId};
use openecraft_core::phases;
use openecraft_jobs::{Ctx, Runner, Slots};
use std::collections::HashSet;
use std::panic::{catch_unwind, AssertUnwindSafe};

/// A table made, none for a report the registry does not have, or an error where making it failed.
type Table = (ReportId, Result<Option<MadeReport>, ()>);

/// The tables of the reports the window asks for ([`super::reports_drawn`]), as the build of their analysis hands them over.
pub(super) enum Drawn {
    /// None changed: those the report queries hold.
    Kept(Vec<MadeReport>),
    /// They are to be made.
    ToMake(Box<ToMake>),
}

/// The reports `ids` with the project and a copy of its analysis to make their tables from.
pub(super) struct ToMake {
    prj: Project,
    analysis: Analysis,
    ids: Vec<ReportId>,
    lang: openecraft_i18n::Lang,
}

impl Drawn {
    /// The tables of `ids` or what they are made from; none without any. `issues`: those the tables that read them are to
    /// show. The analysis is copied only where a table has to be made.
    pub(super) fn of(prj: &Project, analysis: &mut Analysis, issues: Vec<Issue>, ids: &[ReportId], lang: openecraft_i18n::Lang) -> Option<Drawn> {
        if ids.is_empty() {
            return None;
        }
        let ids = once(ids);
        let own = std::mem::replace(&mut analysis.issues, issues);
        let kept = phases::time("tables kept", || analysis.kept_reports(prj, &ids));
        let issues = std::mem::replace(&mut analysis.issues, own);
        if let Some(kept) = kept {
            return Some(Drawn::Kept(kept));
        }
        let mut analysis = phases::time("copy of the analysis", || analysis.copy());
        analysis.issues = issues;
        Some(Drawn::ToMake(Box::new(ToMake { prj: prj.clone(), analysis, ids, lang })))
    }
}

/// The checks of an analysis built beside the window: they start once its tables are over ([`Session::start_checks`]).
pub(super) struct ToCheck {
    /// The project, the queries and the routing as the analysis took them.
    pub(super) snapshot: Snapshot3,
    pub(super) checks: Vec<Check>,
    /// Those of the project, as they were before tables were put into the analysis.
    pub(super) reports: Vec<Report>,
    pub(super) rev: u64,
    pub(super) lang: openecraft_i18n::Lang,
    /// The project was the committed one ([`Session::all_committed`]).
    pub(super) committed: bool,
}

/// The tables of the analysis shown that are being made beside the window.
#[derive(Default)]
pub(super) struct Making {
    jobs: Slots<(), (), Table>,
    /// The analysis (its `id`) they are of.
    of: u64,
    /// Those not there yet.
    left: Vec<ReportId>,
    /// The report blocks that follow the project are to get their pages once all are there. Kept when the job is stopped
    /// for another build ([`Making::is_owed`]).
    follow: bool,
}

impl Making {
    pub(super) fn is_over(&self) -> bool {
        self.jobs.is_empty()
    }

    pub(super) fn waits_for(&self, id: ReportId) -> bool {
        self.left.contains(&id)
    }

    /// The job was stopped for a build that was to bring them, and no analysis was adopted since.
    pub(super) fn is_owed(&self) -> bool {
        self.follow && self.is_over()
    }

    /// Nothing is made or owed any more: another analysis is shown, or all are there.
    pub(super) fn cancel(&mut self) {
        self.jobs.cancel(&());
        *self = Making::default();
    }

    /// The report blocks wait for the tables; `false`: they are all there.
    pub(super) fn holds_back_blocks(&mut self) -> bool {
        self.follow = !self.is_over();
        self.follow
    }
}

/// `kinds` without the repeated ones.
fn once(kinds: &[ReportId]) -> Vec<ReportId> {
    let mut seen = HashSet::new();
    kinds.iter().copied().filter(|id| seen.insert(*id)).collect()
}

/// Makes the tables of `kinds` on the thread of the build and those it may spread over, since a plugin or a large project may
/// take its time: the reports of `analysis` then give them at once, for as long as it is shown. They are made outside the
/// queries, which the window asks for other tables meanwhile; the table of one that declares its reads is then kept by them
/// over edits ([`Analysis::make_report`]).
pub(super) fn make_tables(analysis: &mut Analysis, prj: &Project, kinds: &[ReportId], cancelled: impl Fn() -> bool + Sync) {
    let from = &*analysis;
    let made = phases::time("tables", || par_map(&once(kinds), |id| if cancelled() { None } else { from.compute_report(prj, *id) }));
    made.into_iter().flatten().for_each(|made| analysis.put_report(made));
}

impl Session {
    /// The analysis just built is the one shown: the tables made for the one before are not of it, and those of `drawn` are
    /// put into it, or made beside the window.
    pub(super) fn adopt_tables(&mut self, drawn: Option<Drawn>) {
        let an = self.analysis.id;
        self.making.cancel();
        let Ok(st) = self.reports.get_mut() else { return };
        let wanted: Vec<ReportId> = st.wanted.iter().copied().collect();
        // The jobs of the analysis before make tables of it.
        for id in wanted {
            st.jobs.cancel(&id);
            st.running.remove(&id);
        }
        st.failed.clear();
        st.absent.clear();
        let drawn = match drawn {
            Some(Drawn::ToMake(drawn)) => drawn,
            Some(Drawn::Kept(kept)) => return kept.into_iter().for_each(|made| self.take_table(made.id(), Ok(Some(made)))),
            None => return,
        };
        let Some(runner) = self.runner.clone() else { return };
        st.running.extend(drawn.ids.iter().map(|id| (*id, an)));
        (self.making.of, self.making.left) = (an, drawn.ids.clone());
        let job = move |ctx: &Ctx<Table>| {
            openecraft_i18n::with_lang(drawn.lang, || {
                let ToMake { prj, analysis, ids, .. } = &*drawn;
                let make = |id: &ReportId| {
                    if ctx.cancelled() {
                        return;
                    }
                    // One that fails leaves the others as they are.
                    let made = catch_unwind(AssertUnwindSafe(|| analysis.compute_report(prj, *id))).map_err(|_| ());
                    ctx.partial((*id, made));
                };
                // The column offsets of the pages are found once for all of them.
                phases::time("tables", || openecraft_core::frame::with_column_offsets(prj, || _ = par_map(ids, make)));
            })
        };
        self.making.jobs.start(&runner, (), openecraft_i18n::tr("Generating the report"), job);
    }

    /// Puts the tables made beside the window into the analysis shown; after the last one the report blocks that follow the
    /// project get their pages, when no change came meanwhile (the build after it does it then).
    pub(super) fn take_tables(&mut self) {
        let Some(job) = self.making.jobs.get(&()) else { return };
        // Asked first: a table that comes after it is taken in the next frame, not lost with the job.
        let over = job.is_over();
        let made = job.take_partials();
        if self.making.of != self.analysis.id {
            return self.making.cancel();
        }
        for (id, made) in made {
            self.making.left.retain(|left| *left != id);
            self.take_table(id, made);
        }
        if !over {
            return;
        }
        // None is left unless the job itself failed.
        for id in std::mem::take(&mut self.making.left) {
            self.take_table(id, Err(()));
        }
        let follow = self.making.follow;
        self.making.cancel();
        if follow && self.analysis_current() {
            self.follow_report_blocks();
        } else {
            // Owed until an analysis is adopted, as after `stop_tables`.
            self.making.follow = follow;
        }
    }

    /// What the checks of the analysis shown run on, taken before its tables are put into it.
    pub(super) fn to_check(&self, plugins: &Plugins, snapshot: Snapshot3, committed: bool, lang: openecraft_i18n::Lang) -> ToCheck {
        ToCheck { snapshot, checks: plugins.checks().cloned().collect(), reports: self.analysis.reports().to_vec(), rev: self.analysis_rev, lang, committed }
    }

    /// Starts the checks that wait for the tables of the analysis shown, once none is being made any more: the last was
    /// taken, or their job failed or was stopped. While the analysis is not that of the project as it is now they go on
    /// waiting: the build that is due drops them ([`Session::cancel_checking`]).
    pub(super) fn start_checks(&mut self) {
        if !self.making.is_over() || !self.analysis_current() {
            return;
        }
        let Some(waiting) = self.checks_waiting.take() else { return };
        // The front end took its runner back meanwhile: they run here.
        let runner = self.runner.clone().unwrap_or_else(Runner::inline);
        self.check_beside(&runner, *waiting);
    }

    /// The checks of the analysis before end, or do not start: they read a state that is gone.
    pub(super) fn cancel_checking(&mut self) {
        self.checking.cancel(&());
        self.drop_waiting_checks();
    }

    /// The checks that wait do not start.
    pub(super) fn drop_waiting_checks(&mut self) {
        if let Some(waiting) = self.checks_waiting.take() {
            // The queries of a large project are not freed in a frame.
            self.discard(waiting);
        }
    }

    fn take_table(&mut self, id: ReportId, made: Result<Option<MadeReport>, ()>) {
        let (an, of_issues) = (self.analysis.id, self.reads_issues(id));
        let Ok(st) = self.reports.get_mut() else { return };
        st.running.remove(&id);
        let made = match made {
            Ok(Some(made)) => made,
            Ok(None) => {
                st.absent.insert((id, an));
                return;
            }
            // Made here the next time it is asked for, where a failure shows.
            Err(()) => {
                st.failed.insert((id, an));
                return;
            }
        };
        let table = made.table().clone();
        self.analysis.put_report(made);
        // The checks may have ended since: the queries give the table, or make it again from the issues of now.
        if of_issues {
            return;
        }
        st.tables.insert(id, (an, table.clone()));
        // Given without asking the queries, which the tables still being made may hold: the window would compute it here. Not
        // one that reads more than the project and the settings.
        if self.analysis.reports().iter().any(|r| r.name == id.as_str() && r.stamp.is_none()) {
            self.analysis.hold_report(id, table, openecraft_core::settings::stamp);
        }
    }

    /// The jobs making tables of the analysis shown stop. The pages of the report blocks stay owed until an analysis is
    /// adopted: the build that is to bring it may end for a language or plugins that are no longer those of now.
    pub(super) fn stop_tables(&mut self) {
        let follow = self.making.follow;
        self.making.cancel();
        self.making.follow = follow;
        if let Ok(st) = self.reports.get_mut() {
            for (id, _) in std::mem::take(&mut st.running) {
                st.jobs.cancel(&id);
            }
        }
    }

    /// Has a window draw from [`Session::analysis`] (`on`) or ends it: a report whose table is not there yet gives the last
    /// one meanwhile, and computes nothing on the thread of the window. Everything else that asks the analysis gets the table
    /// of the project it was built from.
    pub fn draw_analysis(&mut self, on: bool) {
        self.analysis.behind = on && !self.analysis_current();
        self.analysis.late = if on { self.making.left.clone() } else { Vec::new() };
    }
}
