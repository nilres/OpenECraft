use super::*;

#[test]
fn an_id_is_a_client_and_a_counter() {
    let id = make(3, 42);
    assert_eq!((client_of(id), counter_of(id)), (3, 42));
    assert_eq!(make(0, 7), 7);
    assert_eq!(client_of(make(u16::MAX, COUNTER_MAX)), u16::MAX);
    assert_eq!(counter_of(make(u16::MAX, COUNTER_MAX)), COUNTER_MAX);
}
