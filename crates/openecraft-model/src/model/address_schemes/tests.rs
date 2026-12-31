use super::*;

fn scheme(input: &str, output: &str, analog_input: &str, analog_output: &str) -> AddressScheme {
    AddressScheme { name: "House".into(), input: input.into(), output: output.into(), analog_input: analog_input.into(), analog_output: analog_output.into() }
}

#[test]
fn counters_write_octal_padded_and_offset_numbers_and_read_them_back() {
    let schemes = [
        (scheme("X{point:03o}", "Y{point:03o}", "", ""), "X021", "Y021", Some("IW2")),
        (scheme("1{point+1:04}", "0{point+1:04}", "3{word+1:04}", "4{word+1:04}"), "10018", "00018", Some("30002")),
        (scheme("I{word}.{bit16:02}", "Q{word}.{bit16:02}", "I{word}", "Q{word}"), "I1.01", "Q1.01", Some("I1")),
        (scheme("E{byte:x}.{bit}", "A{byte:x}.{bit}", "EW{byte}", "AW{byte}"), "E2.1", "A2.1", Some("EW2")),
    ];
    for (s, input, output, word) in schemes {
        s.check().unwrap();
        assert_eq!((s.bit(true, 2, 1).unwrap(), s.bit(false, 2, 1).unwrap(), s.word(true, 2)), (input.to_string(), output.to_string(), word.map(str::to_string)));
        for byte in 0..40 {
            for bit in 0..8 {
                for input in [true, false] {
                    assert_eq!(s.read_bit(&s.bit(input, byte, bit).unwrap()), Some(Address { input, byte, bit, slot: None }));
                }
            }
            assert!(s.word(true, byte).is_none_or(|w| s.read_word(&w) == Some((true, byte))));
        }
    }
}

#[test]
fn a_word_counter_names_no_odd_byte_and_a_wrong_text_is_no_address() {
    let s = scheme("X{point:03o}", "Y{point:03o}", "D{word}", "R{word}");
    assert_eq!((s.word(true, 6), s.word(true, 7)), (Some("D3".into()), None));
    for text in ["X21", "X028", "X", "X0210x", "Z021", "é021", ""] {
        assert_eq!(s.read_bit(text), None, "{text}");
    }
    assert_eq!(s.read_bit(" x021 "), Some(Address { input: true, byte: 2, bit: 1, slot: None }));
}

#[test]
fn a_scheme_that_cannot_name_or_tell_apart_its_points_is_refused() {
    for (s, why) in [
        (scheme("X{byte}", "Y{point}", "", ""), "a digital address counts"),
        (scheme("X{point}", "X{point}", "", ""), "write the same addresses"),
        (scheme("X{point}", "Y{point}", "X{word}", ""), "write the same addresses"),
        (scheme("X{byte}{bit}", "Y{point}", "", ""), "needs text behind it"),
        (scheme("X{slot}", "Y{point}", "", ""), "unknown counter {slot}"),
        (scheme("X{point:4}", "Y{point}", "", ""), "unknown counter"),
        (scheme("X{point", "Y{point}", "", ""), "a brace has no counterpart"),
        (scheme("X{point}", "Y{point}", "D{point}", ""), "an analog address counts"),
        (scheme("X{point}", "", "", ""), "a digital address counts"),
        (AddressScheme { name: " ".into(), ..scheme("X{point}", "Y{point}", "", "") }, "needs a name"),
    ] {
        let e = openecraft_i18n::with_lang(openecraft_i18n::Lang::En, || s.check()).unwrap_err();
        assert!(e.contains(why), "{s:?}: {e}");
    }
}
