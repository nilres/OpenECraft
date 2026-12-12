use super::*;

#[test]
fn nothing_is_measured_without_a_measurement() {
    assert!(!measuring());
    assert_eq!(time("read", || 7), 7);
    let ((), phases) = measure(|| ());
    assert!(phases.is_empty());
}

#[test]
fn phases_are_named_inside_each_other_and_summed() {
    let (out, phases) = measure(|| {
        time("read", || std::thread::sleep(Duration::from_millis(2)));
        time("normalise", || {
            time("ids", || ());
            time("ids", || ());
        });
        time("read", || 3)
    });
    assert_eq!(out, 3);
    assert_eq!(phases.names().collect::<Vec<_>>(), ["read", "normalise/ids", "normalise"]);
    assert!(phases.get("read").is_some_and(|t| t >= Duration::from_millis(2)));
    assert!(phases.get("normalise").unwrap() >= phases.get("normalise/ids").unwrap());
    assert!(!measuring(), "the measurement ends with its closure");
    assert!(phases.to_string().starts_with("read "));
}

#[test]
fn a_measurement_inside_another_counts_in_both() {
    let ((inner, ()), outer) = measure(|| {
        let inner = measure(|| time("parse", || ())).1;
        (inner, time("resolve", || ()))
    });
    assert_eq!(inner.names().collect::<Vec<_>>(), ["parse"]);
    assert_eq!(outer.names().collect::<Vec<_>>(), ["parse", "resolve"]);
}
