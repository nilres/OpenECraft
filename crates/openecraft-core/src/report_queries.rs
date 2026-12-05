//! Report tables as queries (roadmap 2.4, `docs/architecture/queries.md`): one
//! `report(name)` query per report, kept from analysis to analysis in [`ReportDb`].
//! A report that declares what it reads ([`Report::reads`], through a [`Reader`]) is
//! computed again only when one of those areas or the language changed; the others
//! (the old `fn(&Project, &Analysis)`) are wrapped: they read everything, so they
//! are computed again with every analysis, as before.

use crate::analysis::Analysis;
use crate::ext::Report;
use crate::model::{Layout, Project};
use crate::parts::Part;
use crate::table::Table;
use openecraft_query::{Db, Durability, Error, Query};
use std::cell::Cell;
use std::sync::{Arc, Mutex};

/// A part of the project a report can declare to read ([`Reader::project`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Area {
    /// The panel layout (`Project::layout`).
    Layout,
    /// The parts of the project (`Project::parts`).
    Parts,
}

/// What a report that declares its reads gets: the project, with the reads recorded.
pub struct Reader<'a> {
    prj: &'a Project,
    db: Option<&'a Db>,
}

impl<'a> Reader<'a> {
    /// The project, for a report that reads only `areas` of it (and the language):
    /// it is computed again only when one of them changes. Reading more is a bug the
    /// tests of the report catch (an edit of another area must not change its table).
    pub fn project(&self, areas: &[Area]) -> &'a Project {
        if let Some(db) = self.db {
            for a in areas {
                // Only the read is recorded; the value is `prj`.
                let _ = match a {
                    Area::Layout => db.input::<_, Arc<Layout>>("layout", &()).map(drop),
                    Area::Parts => db.input::<_, Arc<Vec<Part>>>("parts", &()).map(drop),
                };
            }
        }
        self.prj
    }
}

type Context = (*const Project, *const Analysis);

thread_local! {
    /// The project and analysis of the report being computed (a query is a plain
    /// function of the database, so they are handed over here).
    static CONTEXT: Cell<Option<Context>> = const { Cell::new(None) };
}

static REPORT: Query<String, Table> = Query { name: "report", run: report };

fn report(db: &Db, name: String) -> Result<Table, Error> {
    db.input::<_, String>("language", &())?;
    let (prj, an) = CONTEXT.with(Cell::get).expect("a report query runs inside ReportDb::table");
    // SAFETY: `ReportDb::table` sets the context from references that outlive the call and clears it before returning.
    let (prj, an) = unsafe { (&*prj, &*an) };
    let Some(r) = an.reports().iter().find(|r| r.name == name) else { return Ok(Table::default()) };
    db.input::<_, (usize, usize)>("report_fn", &name)?;
    let table = match &r.reads {
        Some(reads) => reads(&Reader { prj, db: Some(db) }),
        None => {
            // Wrapped: reads everything, so every analysis is a change.
            db.input::<_, u64>("analysis", &())?;
            (r.run)(prj, an)
        }
    };
    Ok(table.unwrap_or_default())
}

#[derive(Default)]
struct Inner {
    db: Db,
    /// The analysis the inputs were last set for.
    synced: u64,
    layout: Option<Arc<Layout>>,
    parts: Option<Arc<Vec<Part>>>,
}

/// The report queries of a project, shared by the analyses built one after the other
/// with the same [`crate::analysis::QueryDb`]. A clone starts cold.
#[derive(Default)]
pub struct ReportDb(Arc<Mutex<Inner>>);

impl Clone for ReportDb {
    fn clone(&self) -> Self {
        Self::default()
    }
}

fn address<T: ?Sized>(f: &Arc<T>) -> usize {
    Arc::as_ptr(f) as *const () as usize
}

impl ReportDb {
    /// A handle to the same queries.
    pub fn share(&self) -> ReportDb {
        ReportDb(self.0.clone())
    }

    /// Tells the queries which functions the reports of the registry run now (the plugin
    /// set is an input: a report with another function is computed again).
    pub fn register(&self, reports: &[Report]) {
        let Ok(mut s) = self.0.lock() else { return };
        for r in reports {
            let reads = r.reads.as_ref().map_or(0, address);
            s.db.set_input("report_fn", &r.name, (address(&r.run), reads), Durability::High);
        }
    }

    /// The table of `r` for `prj` and its analysis `an`; `None` when the queries cannot
    /// serve it (an analysis that was not built, a report asked for by a report).
    pub fn table(&self, prj: &Project, an: &Analysis, r: &Report) -> Option<Arc<Table>> {
        if an.id == 0 {
            return None;
        }
        let mut s = self.0.try_lock().ok()?;
        let s = &mut *s;
        if s.synced != an.id {
            s.synced = an.id;
            s.db.set_input("analysis", &(), an.id, Durability::Low);
        }
        // Every call: the report reads `prj`, which may be newer than the analysis.
        if s.layout.as_deref() != Some(&prj.layout) {
            let copy = Arc::new(prj.layout.clone());
            s.layout = Some(copy.clone());
            s.db.set_input("layout", &(), copy, Durability::Low);
        }
        if s.parts.as_deref() != Some(&prj.parts) {
            let copy = Arc::new(prj.parts.clone());
            s.parts = Some(copy.clone());
            s.db.set_input("parts", &(), copy, Durability::Low);
        }
        s.db.set_input("language", &(), openecraft_i18n::lang().code().to_string(), Durability::High);
        CONTEXT.with(|c| c.set(Some((prj, an))));
        let table = s.db.get(&REPORT, r.name.clone());
        CONTEXT.with(|c| c.set(None));
        table.ok()
    }

    /// How often a report was computed (not counting kept ones), for tests.
    pub fn recomputed(&self) -> usize {
        self.0.lock().map_or(0, |s| s.db.recomputed("report"))
    }
}
