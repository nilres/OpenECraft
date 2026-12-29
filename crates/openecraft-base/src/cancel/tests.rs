use super::*;

#[test]
fn a_run_hears_of_its_own_cancel_only() {
    assert!(!cancelled());
    assert_eq!(until(&|| true, || 1), (1, false), "nobody asked");
    let (inner, seen) = until(&|| false, || {
        let inner = until(&|| true, || (cancelled(), seen()));
        assert!(!cancelled(), "the outer run goes on");
        inner
    });
    assert_eq!((inner, seen), (((true, true), true), false));
    assert!(!cancelled() && !super::seen());
}

#[test]
fn a_panic_leaves_no_cancel_behind() {
    assert!(std::panic::catch_unwind(|| until(&|| true, || panic!("check"))).is_err());
    assert!(!cancelled());
}

/// The threads a check spreads its work over hear of the cancel, and the check of what they were told.
#[test]
fn the_threads_that_work_for_a_run_hear_of_its_cancel() {
    use crate::parallel::{join, par_map_n};
    let items = [1, 2, 3, 4];
    let (heard, ended) = until(&|| true, || par_map_n(&items, 2, |_| cancelled()));
    assert_eq!((heard, ended), (vec![true; 4], true));
    assert_eq!(until(&|| true, || par_map_n(&items, 2, |i| i * 2)), (vec![2, 4, 6, 8], false), "nobody asked");
    assert_eq!(until(&|| false, || par_map_n(&items, 2, |_| cancelled())), (vec![false; 4], false));
    assert_eq!(until(&|| true, || join(cancelled, || 1)), ((true, 1), true), "the other thread asked");
    assert_eq!(until(&|| true, || join(|| 1, || 2)), ((1, 2), false));
    // Outside of a run there is no cancel, and the threads leave none behind.
    assert_eq!(par_map_n(&items, 2, |_| cancelled()), vec![false; 4]);
    assert!(!cancelled() && !super::seen());
}

/// What is kept for others is made whole inside a cancelled run, and the run is cancelled as before after it.
#[test]
fn what_is_made_uncancelled_hears_of_no_cancel() {
    use crate::parallel::par_map_n;
    let made = || super::uncancelled(|| (cancelled(), par_map_n(&[1, 2], 2, |_| cancelled())));
    assert_eq!(until(&|| true, made), ((false, vec![false; 2]), false));
    assert_eq!(until(&|| true, || (cancelled(), made().0, super::seen(), cancelled())), ((true, false, true, true), true));
}
