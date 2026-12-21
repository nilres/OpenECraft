use super::*;

#[test]
fn a_chosen_suggestion_takes_the_place_of_the_last_line_with_its_indent() {
    assert_eq!(with_last_line("Mot", "Motor"), "Motor");
    assert_eq!(with_last_line("Pump 1\n  Mot", "Motor"), "Pump 1\n  Motor");
    assert_eq!(with_last_line("", "Motor"), "Motor");
}
