use super::*;
use std::sync::{Arc, Mutex};

/// A count that ended without a number says so, instead of counting for good, and is not started again by itself.
#[test]
fn a_count_that_fails_is_told() {
    let mut prj = openecraft_core::sample::demo_project();
    prj.check_settings.set_enabled("safety", false);
    let session = Session::new(prj, None);
    let queue: Arc<Mutex<Vec<openecraft_jobs::Work>>> = Arc::default();
    let q = queue.clone();
    let mut weak = WeakChecks { runner: Some(Runner::new(move |w| q.lock().unwrap().push(w), || {})), ..Default::default() };
    assert!(weak.of(&session)[0].text().contains("being counted"));
    weak.job.as_ref().unwrap().1.cancel();
    let work = queue.lock().unwrap().pop().unwrap();
    work();
    for _ in 0..2 {
        assert!(weak.of(&session)[0].text().contains("could not be counted"), "{:?}", weak.of(&session));
    }
    assert!(queue.lock().unwrap().is_empty());
}
