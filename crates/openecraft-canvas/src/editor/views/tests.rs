use super::*;
use openecraft_core::sample::demo_project;

#[test]
fn view_back_goes_to_the_page_and_the_zoom_left() {
    let prj = demo_project();
    assert!(prj.pages.len() >= 2);
    let mut e = Editor { fit_pending: false, zoom: 2.0, ..Default::default() };
    e.track_view(&prj, 0, false, 0.0);
    assert!(!e.can_step_view(&prj, false));
    // A jump to another page at another zoom.
    e.zoom = 5.0;
    e.track_view(&prj, 1, false, 1.0);
    assert!(e.can_step_view(&prj, false));
    assert_eq!(e.step_view(&prj, false), Some(0));
    // The view is set once its page is drawn, and that is no new entry.
    e.track_view(&prj, 1, false, 1.1);
    assert_eq!(e.zoom, 5.0);
    e.track_view(&prj, 0, false, 1.2);
    assert_eq!(e.zoom, 2.0);
    assert!(!e.can_step_view(&prj, false));
    assert!(e.can_step_view(&prj, true));
    assert_eq!(e.step_view(&prj, true), Some(1));
    e.track_view(&prj, 1, false, 1.3);
    assert_eq!(e.zoom, 5.0);
}

#[test]
fn a_fit_is_kept_apart_from_the_wheel_and_a_new_project_forgets_the_views() {
    let prj = demo_project();
    let mut e = Editor { fit_pending: false, zoom: 2.0, ..Default::default() };
    e.track_view(&prj, 0, false, 0.0);
    // Wheel ticks: one entry.
    for (i, z) in [2.5, 3.0, 3.5].into_iter().enumerate() {
        e.zoom = z;
        let jump = e.view_jumps();
        e.track_view(&prj, 0, jump, 0.1 * (i + 1) as f64);
    }
    // Fit by its key right after the wheel: an entry of its own.
    e.zoom = 1.0;
    e.fitted_by_key();
    let jump = e.view_jumps();
    assert!(jump);
    e.track_view(&prj, 0, jump, 0.45);
    assert_eq!(e.step_view(&prj, false), Some(0));
    e.track_view(&prj, 0, false, 0.5);
    assert_eq!(e.zoom, 3.5);
    assert_eq!(e.step_view(&prj, false), Some(0));
    e.track_view(&prj, 0, false, 0.6);
    assert_eq!(e.zoom, 2.0);
    e.project_replaced();
    assert!(!e.can_step_view(&prj, true) && !e.can_step_view(&prj, false));
}

#[test]
fn views_of_a_deleted_page_are_skipped() {
    let mut prj = demo_project();
    let mut e = Editor { fit_pending: false, ..Default::default() };
    e.track_view(&prj, 0, false, 0.0);
    e.track_view(&prj, 1, false, 1.0);
    e.track_view(&prj, 2, false, 2.0);
    prj.pages.remove(1);
    assert_eq!(e.step_view(&prj, false), Some(0), "page 2 went: back to the first page");
    assert!(!e.can_step_view(&prj, false));
}
