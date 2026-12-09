use super::*;

fn v(page: u64, zoom: f32) -> View {
    View { page, zoom, offset: [0.0, 0.0] }
}

fn all(_: u64) -> bool {
    true
}

#[test]
fn view_back_returns_to_the_last_zoom() {
    let mut h = ViewHistory::default();
    assert!(!h.can_back(all) && !h.can_forward(all));
    h.record(v(1, 1.0), Change::Jump, 0.0);
    assert!(h.can_back(all));
    assert_eq!(h.back(v(1, 4.0), all), Some(v(1, 1.0)));
    assert!(!h.can_back(all));
    assert_eq!(h.forward(v(1, 1.0), all), Some(v(1, 4.0)));
    assert!(!h.can_forward(all));
    assert_eq!(h.back(v(1, 4.0), all), Some(v(1, 1.0)));
}

#[test]
fn wheel_zoom_is_one_entry_until_it_pauses() {
    let mut h = ViewHistory::default();
    // Ticks 0.1 s apart: only the view before the first is kept.
    for (i, z) in [1.0, 1.25, 1.5, 1.75].into_iter().enumerate() {
        h.record(v(1, z), Change::Continuous, i as f64 * 0.1);
    }
    // After a pause the next tick starts a new entry.
    h.record(v(1, 2.0), Change::Continuous, 0.3 + PAUSE + 0.1);
    assert_eq!(h.back(v(1, 2.5), all), Some(v(1, 2.0)));
    assert_eq!(h.back(v(1, 2.0), all), Some(v(1, 1.0)));
    assert_eq!(h.back(v(1, 1.0), all), None);
}

#[test]
fn a_jump_closes_the_continuous_entry() {
    let mut h = ViewHistory::default();
    h.record(v(1, 1.0), Change::Continuous, 0.0);
    h.record(v(1, 2.0), Change::Jump, 0.1);
    // Wheel right after the fit: a new entry, not part of the one before.
    h.record(v(1, 0.5), Change::Continuous, 0.2);
    assert_eq!(h.back(v(1, 0.7), all), Some(v(1, 0.5)));
    assert_eq!(h.back(v(1, 0.5), all), Some(v(1, 2.0)));
    assert_eq!(h.back(v(1, 2.0), all), Some(v(1, 1.0)));
}

#[test]
fn a_new_view_after_going_back_drops_the_views_forward() {
    let mut h = ViewHistory::default();
    h.record(v(1, 1.0), Change::Jump, 0.0);
    h.record(v(2, 1.0), Change::Jump, 1.0);
    assert_eq!(h.back(v(3, 1.0), all), Some(v(2, 1.0)));
    assert!(h.can_forward(all));
    h.record(v(2, 1.0), Change::Jump, 2.0);
    assert!(!h.can_forward(all));
}

#[test]
fn the_depth_is_capped() {
    let mut h = ViewHistory::default();
    for i in 0..(DEPTH as u64 + 10) {
        h.record(v(i, 1.0), Change::Jump, i as f64);
    }
    let mut current = v(999, 1.0);
    let mut n = 0;
    while let Some(prev) = h.back(current, all) {
        current = prev;
        n += 1;
    }
    assert_eq!(n, DEPTH);
    assert_eq!(current, v(10, 1.0), "the oldest views went");
}

#[test]
fn views_of_deleted_pages_are_skipped() {
    let mut h = ViewHistory::default();
    h.record(v(1, 1.0), Change::Jump, 0.0);
    h.record(v(2, 1.0), Change::Jump, 1.0);
    let exists = |p: u64| p != 2;
    assert!(h.can_back(exists));
    assert_eq!(h.back(v(3, 1.0), exists), Some(v(1, 1.0)));
    assert!(!h.can_back(exists));
    let none = |_: u64| false;
    assert!(!h.can_forward(none));
    assert_eq!(h.forward(v(1, 1.0), none), None);
}

#[test]
fn the_same_view_is_kept_once_and_clear_forgets_all() {
    let mut h = ViewHistory::default();
    h.record(v(1, 1.0), Change::Jump, 0.0);
    h.record(v(1, 1.0), Change::Jump, 1.0);
    assert_eq!(h.back(v(1, 2.0), all), Some(v(1, 1.0)));
    assert!(!h.can_back(all));
    h.clear();
    assert!(!h.can_back(all) && !h.can_forward(all));
}
