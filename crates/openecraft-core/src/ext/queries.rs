//! Checks as queries of the engine (`openecraft-query`, roadmap 2.4, B6). A check built with
//! [`Check::declared`] is the query `check(name)`: its inputs are the part of the project it
//! reads ([`Slice`]), its function and the language. An edit that leaves the slice equal
//! recomputes nothing; one that changes it recomputes that check only. A check that reads
//! [`Reads::Everything`] is not asked here: the host runs it after every change.

use super::{Check, Reads, Slice};
use crate::issue::Issue;
use crate::model::Project;
use openecraft_query::{Db, Durability, Error, Query};
use std::sync::Arc;

type RunFn = Arc<dyn Fn(&Slice) -> Vec<Issue> + Send + Sync>;

/// The function of a check as an input: equal for the same function.
struct RunIn(RunFn);

impl PartialEq for RunIn {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

const CHECK: Query<String, Vec<Issue>> = Query { name: "check", run: check_query };

fn check_query(db: &Db, name: String) -> Result<Vec<Issue>, Error> {
    let slice = db.input::<_, Slice>("check_slice", &name)?;
    let run = db.input::<_, RunIn>("check_run", &name)?;
    // Issues with a finished text are made in the language of the run.
    db.input::<_, String>("lang", &())?;
    Ok((run.0)(&slice))
}

/// The issues of the declared checks, kept from run to run. A clone goes on with the
/// results of the original.
#[derive(Clone, Default)]
pub struct CheckQueries {
    db: Db,
}

impl CheckQueries {
    /// The issues `check` finds in `prj`, without its name set; `None` for a check that
    /// reads everything (or when the run was cancelled): the caller runs it.
    pub fn issues(&mut self, check: &Check, prj: &Project) -> Option<Vec<Issue>> {
        let Reads::Declared(d) = &check.reads else { return None };
        self.db.set_input("lang", &(), openecraft_i18n::lang().code().to_string(), Durability::High);
        self.db.set_input("check_run", &check.name, RunIn(d.run.clone()), Durability::High);
        self.db.set_input("check_slice", &check.name, (d.read)(prj), Durability::Low);
        self.db.get(&CHECK, check.name.clone()).ok().map(|v| (*v).clone())
    }

    /// How often declared checks ran their function (not counting results kept).
    pub fn recomputed(&self) -> usize {
        self.db.recomputed(CHECK.name)
    }
}
