use super::*;
use std::sync::mpsc::channel;

fn finished<T: Send + 'static, P>(job: &Job<T, P>) -> Outcome<T> {
    let start = std::time::Instant::now();
    loop {
        if let Some(r) = job.take_outcome() {
            return r;
        }
        assert!(start.elapsed() < openecraft_base::timing::limit(std::time::Duration::from_secs(30)), "the job does not finish");
        std::thread::yield_now();
    }
}

#[test]
fn the_result_is_taken_once() {
    let ctx = egui::Context::default();
    let job = Job::start("adding".into(), &ctx, || 2 + 3);
    assert_eq!(job.label, "adding");
    assert_eq!(finished(&job), Outcome::Done(5));
    assert!(job.take().is_none());
}

#[test]
fn a_failure_is_an_error() {
    let ctx = egui::Context::default();
    let job: Job<u32> = Job::start("failing".into(), &ctx, || panic!("broken file"));
    assert_eq!(finished(&job), Outcome::Failed("broken file".to_string()));
}

#[test]
fn a_job_of_the_editor_reports_and_is_cancelled() {
    let ctx = egui::Context::default();
    let (seen_tx, seen_rx) = channel::<()>();
    let (go_tx, go_rx) = channel::<()>();
    let job: Job<usize, usize> = Job::start_with("laying".into(), &ctx, move |c| {
        let mut n = 0;
        while !c.cancelled() {
            c.progress(0.5, "half");
            c.partial(n);
            n += 1;
            seen_tx.send(()).unwrap();
            go_rx.recv().unwrap();
        }
        n
    });
    seen_rx.recv().unwrap();
    assert_eq!(job.progress(), Progress { fraction: 0.5, label: "half".into() });
    assert_eq!(job.take_partials(), vec![0]);
    job.cancel();
    go_tx.send(()).unwrap();
    assert_eq!(finished(&job), Outcome::Cancelled);
    assert!(job.take().is_none());
}

#[test]
fn a_cancelled_job_gives_an_empty_error_to_take() {
    let ctx = egui::Context::default();
    let (go_tx, go_rx) = channel::<()>();
    let job = Job::start("waiting".into(), &ctx, move || go_rx.recv().is_ok());
    job.cancel();
    go_tx.send(()).unwrap();
    let start = std::time::Instant::now();
    loop {
        if let Some(r) = job.take() {
            assert_eq!(r, Err(String::new()));
            break;
        }
        assert!(start.elapsed() < openecraft_base::timing::limit(std::time::Duration::from_secs(30)));
        std::thread::yield_now();
    }
}
