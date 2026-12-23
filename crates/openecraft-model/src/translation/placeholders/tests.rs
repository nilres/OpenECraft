use super::*;
use crate::translation::Languages;

/// A dictionary of German translations.
fn german(entries: &[(&str, &str)]) -> Languages {
    let mut langs = Languages { targets: vec!["de".into()], ..Languages::default() };
    for (line, t) in entries {
        langs.dictionary.insert(line.to_string(), BTreeMap::from([("de".to_string(), t.to_string())]));
    }
    langs
}

/// The German translation of `line` by `entries`.
fn de(entries: &[(&str, &str)], line: &str) -> Option<String> {
    german(entries).lookup(line, "de").map(Cow::into_owned)
}

#[test]
fn a_placeholder_stands_for_one_whole_run_of_digits() {
    let motor = [("Motor %0", "Motor Nr. %0")];
    for (line, t) in [("Motor 1", "Motor Nr. 1"), ("Motor 40", "Motor Nr. 40"), ("  Motor 007 ", "Motor Nr. 007"), ("Motor 123456789012345678901234567890", "Motor Nr. 123456789012345678901234567890")] {
        assert_eq!(de(&motor, line).as_deref(), Some(t), "{line}");
    }
    for line in ["Motor", "Motor A", "Motor ", "Motor 1a", "Motor 1.5", "Motor -1", "motor 1", "Motor ٣", "Motor ²", "Motor １"] {
        assert_eq!(de(&motor, line), None, "{line}");
    }
    assert_eq!(de(&[("Motor 1%0", "Motor %0")], "Motor 12"), None, "a part of a number is none");
}

#[test]
fn a_decimal_number_takes_two_placeholders_and_the_translation_its_own_separator() {
    let power = [("%0.%1kw", "%0,%1 kW")];
    assert_eq!(de(&power, "1.3kw").as_deref(), Some("1,3 kW"));
    assert_eq!(de(&power, "10.05kw").as_deref(), Some("10,05 kW"));
    assert_eq!(de(&power, "13kw"), None);
}

#[test]
fn the_translation_may_reorder_repeat_and_leave_out_the_numbers() {
    assert_eq!(de(&[("Pump %0 of %1", "Von %1 Pumpen Nr. %0 (%0)")], "Pump 2 of 5").as_deref(), Some("Von 5 Pumpen Nr. 2 (2)"));
    assert_eq!(de(&[("Pump %0 of %1", "Pumpe%1%0")], "Pump 2 of 5").as_deref(), Some("Pumpe52"));
    assert_eq!(de(&[("Pump %0 of %1", "Eine Pumpe")], "Pump 2 of 5").as_deref(), Some("Eine Pumpe"));
}

#[test]
fn the_numbers_of_the_placeholders_are_free_and_the_same_one_twice_is_the_same_number() {
    assert_eq!(de(&[("Pump %7 of %12", "Pumpe %7 von %12")], "Pump 2 of 5").as_deref(), Some("Pumpe 2 von 5"));
    assert_eq!(de(&[("Pump %1 of %0", "Pumpe %1 von %0")], "Pump 2 of 5").as_deref(), Some("Pumpe 2 von 5"));
    let twice = [("Pump %0 on pipe %0", "Pumpe %0 an Rohr %0")];
    assert_eq!(de(&twice, "Pump 3 on pipe 3").as_deref(), Some("Pumpe 3 an Rohr 3"));
    assert_eq!(de(&twice, "Pump 3 on pipe 4"), None);
    assert_eq!(de(&twice, "Pump 3 on pipe 03"), None);
}

#[test]
fn the_own_entry_wins_then_the_one_with_the_fewest_placeholders() {
    let all = [("%0 V supply %1", "a"), ("%0 V supply 2", "b"), ("24 V supply %0", "c"), ("24 V supply 2", "d"), ("%0 V supply %0", "e"), ("%1 V supply %2", "f")];
    for (line, t) in [("24 V supply 2", "d"), ("24 V supply 3", "c"), ("12 V supply 2", "b"), ("12 V supply 3", "a"), ("3 V supply 3", "e")] {
        assert_eq!(de(&all, line).as_deref(), Some(t), "{line}");
    }
    let mut langs = german(&[("Motor %0", "Motor %0")]);
    langs.dictionary.insert("Motor 1".into(), BTreeMap::from([("fr".to_string(), "Moteur un".to_string())]));
    assert_eq!(langs.lookup("Motor 1", "de").as_deref(), Some("Motor 1"), "an own entry without a German translation leaves it to the other");
}

#[test]
fn other_percent_signs_are_text() {
    assert_eq!(de(&[("Load 50 %", "Last 50 %")], "Load 50 %").as_deref(), Some("Last 50 %"));
    assert_eq!(de(&[("Load %0 %", "Last %0 %")], "Load 50 %").as_deref(), Some("Last 50 %"));
    assert_eq!(de(&[("Load %0%", "Last %0%")], "Load 50%").as_deref(), Some("Last 50%"));
    for entry in ["Load %05", "Load %100", "Load %"] {
        assert!(!has(entry), "{entry}");
        assert_eq!(de(&[(entry, "x")], "Load 5"), None, "{entry}");
    }
    // An entry of today with "%0" as plain text: its own text is put out word for word, whatever its translation names.
    let plain = [("Load 100%0", "Last 100%0"), ("Speed", "Drehzahl %5"), ("Text %0", "Text %0 %3")];
    assert_eq!(de(&plain, "Load 100%0").as_deref(), Some("Last 100%0"));
    assert_eq!(de(&plain, "Load 1005"), None);
    assert_eq!(de(&plain, "Speed").as_deref(), Some("Drehzahl %5"));
    assert_eq!(de(&plain, "Text %0").as_deref(), Some("Text %0 %3"));
    assert_eq!(de(&plain, "Text 1"), None, "%3 would be put out in the documentation");
}

#[test]
fn every_line_of_a_text_is_matched_alone_and_lines_of_digits_stay() {
    let langs = german(&[("Motor %0", "Motor Nr. %0"), ("%0.%1", "%0,%1"), ("%0", "Nr. %0")]);
    assert_eq!(langs.translate("Motor 1\n  Motor 2\n2.5\n7\nspare", "de"), "Motor Nr. 1\n  Motor Nr. 2\n2.5\n7\nspare");
    assert_eq!(langs.translate("2.5", "de"), "2.5");
}

#[test]
fn a_translation_names_only_placeholders_of_its_line() {
    for (line, t) in [("Motor %0", "Motor"), ("Motor %0", "%0 %0"), ("Load", "Last 50 %"), ("Motor %3", "Motor %3"), ("Motor", "")] {
        assert_eq!(check(line, t), Ok(()), "{line}: {t}");
    }
    for (line, t, named) in [("Motor %0", "Motor %1", "%1"), ("Motor 1", "Motor %0", "%0"), ("Motor %1", "Motor %12", "%12")] {
        let e = check(line, t).unwrap_err();
        assert!(e.contains(&format!("{named},")) && e.contains(line), "{e}");
    }
}

/// The search by beginnings finds what a comparison with every entry finds.
#[test]
fn the_search_finds_the_same_entries_as_a_pass_over_the_dictionary() {
    let parts = ["1", "2", "12", "%0", "%1", "%10", "%05"];
    let mut dict = Dictionary::new();
    for a in parts {
        dict.insert(format!("Motor {a}"), BTreeMap::new());
        for b in parts {
            dict.insert(format!("{a} V, {b} A"), BTreeMap::new());
            dict.insert(format!("{a}V{b}"), BTreeMap::new());
            dict.insert(format!("{a}V{b}V{a}"), BTreeMap::new());
        }
    }
    let mut found = 0;
    for a in ["1", "2", "12", "05", "%1", "x"] {
        for b in ["1", "2", "12", "010", "%0"] {
            for line in [format!("Motor {a}"), format!("{a} V, {b} A"), format!("{a}V{b}"), format!("{a}V{b}V{a}"), format!("{a}V{a}V{b}")] {
                let mut every: Vec<&str> = dict.iter().filter_map(|(k, tr)| Some(fit(k, tr, &line)?.entry)).collect();
                let mut searched: Vec<&str> = fitting(&dict, &line).iter().map(|f| f.entry).collect();
                every.sort();
                searched.sort();
                assert_eq!(searched, every, "{line}");
                found += every.len();
            }
        }
    }
    assert!(found > 500, "{found}");
}

#[test]
fn the_form_of_a_line_has_a_placeholder_for_each_number_and_fits_the_line() {
    for (line, expected) in [("Motor 040", "Motor %0"), ("1.3kw", "%0.%1kw"), ("Load 100%", "Load %0%"), ("Load %5", "Load %%0"), ("Load 50%60", "Load %0%%1"), ("Motor %0", "Motor %%0"), ("Größe 3 ä", "Größe %0 ä")] {
        let made = form(line).unwrap();
        assert_eq!(made, expected);
        assert_eq!(de(&[(&made, &made)], line).as_deref(), Some(line), "{made}");
    }
    assert_eq!(form("Motor A"), None);
    let numbers = |n: usize| "a1 ".repeat(n);
    assert!(form(&numbers(100)).unwrap().contains("a%99 "));
    assert_eq!(form(&numbers(101)), None, "more numbers than placeholders");
}
