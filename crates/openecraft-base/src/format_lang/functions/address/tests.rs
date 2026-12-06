use super::*;
use crate::format_lang::find_function;

fn call(name: &str, args: &[Value]) -> Result<Value, String> {
    let f = find_function(name).unwrap();
    assert!(args.len() >= f.least && f.most.is_none_or(|m| args.len() <= m), "{name}");
    (f.code)(args)
}

fn text(t: &str) -> Value {
    Value::Text(t.to_string())
}

fn num(x: f64) -> Value {
    Value::Num(x)
}

fn add(a: &str, bits: f64, start: f64, size: f64) -> Value {
    call("address_add", &[text(a), num(bits), num(start), num(size)]).unwrap()
}

#[test]
fn an_address_is_taken_apart() {
    assert_eq!(call("address_byte", &[text("2.3")]).unwrap(), num(2.0));
    assert_eq!(call("address_bit", &[text("2.3")]).unwrap(), num(3.0));
    assert_eq!(call("address_bit", &[text("2.10")]).unwrap(), num(10.0));
    // A byte alone, also as a whole number; a number with a fraction is no address (1.10 would read as 1.1).
    assert_eq!(call("address_bit", &[text("7")]).unwrap(), num(0.0));
    assert_eq!(call("address_byte", &[num(4.0)]).unwrap(), num(4.0));
    assert!(call("address_byte", &[num(4.5)]).is_err());
    assert!(call("address_add", &[num(1.10), num(1.0)]).is_err());
    assert!(call("address_bit", &[num(0.10)]).is_err());
    for bad in ["", "a.1", "1.", ".1", "1.2.3", "-1.0", "%0.1", "I%0.1", "I 0.1"] {
        assert!(call("address_byte", &[text(bad)]).is_err(), "{bad}");
    }
}

#[test]
fn bits_are_counted_with_the_bits_of_a_byte_in_use() {
    // The examples of E-28-361.
    for (a, n, start, size, want) in [
        ("0.0", 3.0, 0.0, 8.0, "0.3"),
        ("0.0", 11.0, 0.0, 8.0, "1.3"),
        ("0.0", 11.0, 0.0, 16.0, "0.11"),
        ("0.0", 20.0, 0.0, 16.0, "1.4"),
        ("0.0", 2.0, 0.0, 4.0, "0.2"),
        ("0.0", 5.0, 0.0, 4.0, "1.1"),
        ("0.4", 2.0, 4.0, 4.0, "0.6"),
        ("0.5", 5.0, 4.0, 4.0, "1.6"),
    ] {
        assert_eq!(add(a, n, start, size), text(want), "{a} + {n}");
    }
    assert_eq!(call("address_add", &[text("0.7"), num(1.0)]).unwrap(), text("1.0"));
    assert_eq!(call("address_add", &[text("1.0"), num(-1.0)]).unwrap(), text("0.7"));
    assert!(call("address_add", &[text("0.0"), num(-1.0)]).is_err());
    assert!(call("address_add", &[text("0.3"), num(1.0), num(4.0), num(4.0)]).is_err());
    assert!(call("address_add", &[text("0.0"), num(1.0), num(0.0), num(0.0)]).is_err());
    assert!(call("address_add", &[text("0.0"), num(0.5)]).is_err());
    // Three values: the bits from the start bit to the end of the byte.
    assert_eq!(call("address_add", &[text("0.7"), num(1.0), num(4.0)]).unwrap(), text("1.4"));
    assert_eq!(call("address_add", &[text("0.4"), num(6.0), num(4.0)]).unwrap(), text("1.6"));
    assert!(call("address_add", &[text("0.0"), num(1.0), num(8.0)]).is_err());
}

#[test]
fn the_operand_of_a_plc_address_is_kept() {
    assert_eq!(call("address_add", &[text("I0.6"), num(3.0)]).unwrap(), text("I1.1"));
    assert_eq!(call("address_add", &[text("E1.7"), num(1.0)]).unwrap(), text("E2.0"));
    assert_eq!(call("address_add", &[text("%IX1.7"), num(1.0)]).unwrap(), text("%IX2.0"));
    assert_eq!(call("address_byte_add", &[text("Q0.0"), num(2.0)]).unwrap(), text("Q2.0"));
    assert_eq!(call("address_word_add", &[text("%QX0.0"), num(20.0)]).unwrap(), text("%QX2.4"));
    assert_eq!(call("address_next_even_byte", &[text("A1.5")]).unwrap(), text("A2.0"));
    assert_eq!(call("address_byte", &[text("I2.3")]).unwrap(), num(2.0));
    assert_eq!(call("address_bit", &[text("%IX2.3")]).unwrap(), num(3.0));
}

#[test]
fn bytes_and_words_are_counted_apart() {
    assert_eq!(call("address_byte_add", &[text("2.3"), num(4.0)]).unwrap(), text("6.3"));
    assert!(call("address_byte_add", &[text("2.3"), num(-3.0)]).is_err());
    assert_eq!(call("address_word_add", &[text("0.0"), num(3.0)]).unwrap(), text("0.3"));
    assert_eq!(call("address_word_add", &[text("0.0"), num(20.0)]).unwrap(), text("2.4"));
    assert_eq!(call("address_word_add", &[text("1.2"), num(20.0)]).unwrap(), text("3.6"));
    assert_eq!(call("address_word_add", &[text("2.4"), num(-5.0)]).unwrap(), text("0.15"));
    assert!(call("address_word_add", &[text("0.16"), num(1.0)]).is_err());
}

#[test]
fn the_next_even_byte_is_always_a_later_one() {
    for (a, want) in [("0.0", "2.0"), ("1.5", "2.0"), ("2.7", "4.0"), ("3", "4.0")] {
        assert_eq!(call("address_next_even_byte", &[text(a)]).unwrap(), text(want), "{a}");
    }
}
