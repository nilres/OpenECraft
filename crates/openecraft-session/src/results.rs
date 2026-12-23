//! What the analysis of an opened project takes from the results cache of its folder
//! (`openecraft_core::store::results`, roadmap 2.11) and keeps there:
//!
//! - the scans of each page for the netlists, by the page and the symbols of the project: a
//!   page changed since the last open is the only one scanned again;
//! - the findings of the built-in checks (`Check::stored`), by the whole project: most of the
//!   time of an open. A check reads what it likes of the project and its analysis, so any
//!   change of the project runs them again.
//!
//! The language, the settings and the dictionary of this computer are part of both names; the
//! cache itself fits one build only. The page index is not kept: hashing the page costs what
//! building its entries does. The connections, the wiring and the routing are not kept either.

use crate::worker::{read_issues, write_issues};
use openecraft_core::analysis::QueryDb;
use openecraft_core::model::Project;
use openecraft_core::store::cache::Write;
use openecraft_core::store::results::{Keys, Place, Results};

/// The results of a project adopted from its folder, until the analysis is built.
pub(crate) struct Adopted {
    place: Place,
    around: String,
    keys: Keys,
    kept: Results,
}

/// What the results read besides the project.
fn around() -> String {
    openecraft_core::translation::with_system(|dictionary| format!("{:?}", (openecraft_i18n::lang().code(), openecraft_core::settings::installed(), dictionary)))
}

fn scan(page: &str) -> String {
    format!("scan/{page}")
}

fn checks(project: &str) -> String {
    format!("check/{project}/")
}

/// Gives the queries of `cache` the results kept at `place` that are those of `prj`, for the
/// next analysis of `prj` and its checks. None for a project without keys: nothing is taken or kept.
pub(crate) fn adopt(place: Place, prj: &Project, cache: &mut QueryDb) -> Option<Adopted> {
    let around = around();
    let keys = Keys::of(prj, &around)?;
    let kept = place.read();
    let scans: Vec<Option<&[u8]>> = keys.pages.iter().map(|page| kept.get(&scan(page)).map(Vec::as_slice)).collect();
    if scans.iter().any(Option::is_some) {
        cache.net_queries_mut().adopt_scans(prj, &scans);
    }
    let prefix = checks(&keys.project);
    let known = kept.iter().filter_map(|(name, bytes)| Some((name.strip_prefix(&prefix)?.to_string(), read_issues(std::str::from_utf8(bytes).ok()?).ok()?))).collect();
    cache.checks_mut().adopt(known);
    Some(Adopted { place, around, keys, kept })
}

impl Adopted {
    /// The write of the results of the analysis built in `cache`, when they are not those kept;
    /// none either when a setting changed while it was built.
    pub(crate) fn keep(self, cache: &mut QueryDb) -> Option<Write> {
        let found = cache.checks_mut().take_found();
        if around() != self.around {
            return None;
        }
        let prefix = checks(&self.keys.project);
        if cache.scanned() == 0 && found.keys().all(|check| self.kept.contains_key(&format!("{prefix}{check}"))) {
            // Everything was taken from the cache.
            return None;
        }
        let mut results = Results::new();
        for (page, bytes) in self.keys.pages.iter().zip(cache.net_queries_mut().scans()) {
            results.extend(bytes.map(|bytes| (scan(page), bytes)));
        }
        for (check, issues) in found {
            // Only what reads back as it was found: a text that is not in the catalog does not.
            let written = write_issues(&issues).ok().filter(|text| read_issues(text).is_ok_and(|read| read == issues));
            results.extend(written.map(|text| (format!("{prefix}{check}"), text.into_bytes())));
        }
        (results != self.kept).then(|| self.place.write(results))
    }
}

#[cfg(test)]
mod tests;
