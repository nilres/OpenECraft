use super::*;

fn hash(number: &str) -> String {
    blake3::hash(number.as_bytes()).to_hex()[..8].to_string()
}

#[test]
fn the_path_follows_from_the_part_number() {
    assert_eq!(stem("SIE.3RT2015-1BB41"), "SIE/3RT2015-1BB41");
    assert_eq!(stem("PXC.3209510.A"), "PXC/3209510.A");
    // Without a `.`: the folder `_`; a prefix `_` of its own is escaped, so the two never meet.
    assert_eq!(stem("CABLE-4G1.5"), "CABLE-4G1/5");
    assert_eq!(stem("TERMINAL"), "_/TERMINAL");
    assert_eq!(stem("_.TERMINAL"), "%5F/TERMINAL");
    // An empty prefix or rest is a name of its own.
    assert_eq!(stem(".X"), "%/X");
    assert_eq!(stem("X."), "X/%");
    assert_eq!(stem(""), "_/%");
}

#[test]
fn each_unsafe_character_is_escaped() {
    for (c, hex) in [('/', "2F"), ('\\', "5C"), (':', "3A"), ('*', "2A"), ('?', "3F"), ('"', "22"), ('<', "3C"), ('>', "3E"), ('|', "7C"), ('%', "25"), ('\t', "09"), ('\u{7f}', "7F")] {
        assert_eq!(stem(&format!("A.B{c}C")), format!("A/B%{hex}C"), "{c:?}");
        assert_eq!(stem(&format!("A{c}.B")), format!("A%{hex}/B"), "{c:?}");
    }
    // A control character beyond ASCII: each of its bytes.
    assert_eq!(stem("A.B\u{85}"), "A/B%C2%85");
    // Other characters stay, also beyond ASCII.
    assert_eq!(stem("ABB.Ä-1 (2)+3,4;5'6"), "ABB/Ä-1 (2)+3,4;5'6");
}

#[test]
fn a_trailing_dot_or_space_is_escaped() {
    assert_eq!(stem("A.B."), "A/B%2E");
    assert_eq!(stem("A.B "), "A/B%20");
    assert_eq!(stem("A .B"), "A%20/B");
    // Inside the name they stay.
    assert_eq!(stem("A.B C.D"), "A/B C.D");
}

#[test]
fn reserved_names_get_a_percent_before_them() {
    for name in ["CON", "PRN", "AUX", "NUL", "COM1", "COM9", "LPT1", "LPT9"] {
        assert_eq!(stem(&format!("{name}.{name}")), format!("%{name}/%{name}"));
        // With an extension too: Windows reserves `CON.txt` as well.
        assert_eq!(stem(&format!("X.{name}.1")), format!("X/%{name}.1"));
        assert_eq!(stem(&format!("X.{name} .1")), format!("X/%{name} .1"));
    }
    // In any case: the prefix folder is upper case, a lower-case name has the hash.
    assert_eq!(stem("con.X"), format!("%CON/X~{}", hash("con.X")));
    assert_eq!(stem("X.Con"), format!("X/Con~{}", hash("X.Con")));
    // Names that only start like one are not reserved.
    for name in ["CONSOLE", "COM10", "LPT0", "NULL", "AUX1"] {
        assert_eq!(stem(&format!("X.{name}")), format!("X/{name}"));
    }
}

#[test]
fn numbers_that_differ_only_in_case_get_two_files() {
    let (upper, lower) = (stem("SIE.3RT2015-1BB41"), stem("SIE.3rt2015-1bb41"));
    assert_eq!(lower, format!("SIE/3rt2015-1bb41~{}", hash("SIE.3rt2015-1bb41")));
    assert_ne!(upper.to_lowercase(), lower.to_lowercase());
    // The prefix folder is one, the files are two.
    let mixed = stem("sie.3RT2015-1BB41");
    assert!(mixed.starts_with("SIE/3RT2015-1BB41~"), "{mixed}");
    let names = [upper, lower, mixed, stem("Sie.3RT2015-1BB41")];
    let folded: std::collections::BTreeSet<String> = names.iter().map(|n| n.to_lowercase()).collect();
    assert_eq!(folded.len(), names.len(), "{names:?}");
    // A lower-case letter beyond ASCII counts too.
    assert!(stem("X.Ä").ends_with("Ä") && stem("X.ä").contains('~'));
}

#[test]
fn long_numbers_are_cut_and_get_the_hash() {
    let fits = format!("X.{}", "A".repeat(MAX));
    assert_eq!(stem(&fits), format!("X/{}", "A".repeat(MAX)));
    let long = format!("X.{}", "A".repeat(MAX + 1));
    let other = format!("X.{}B", "A".repeat(MAX));
    let name = stem(&long);
    assert_eq!(name, format!("X/{}~{}", "A".repeat(MAX - 9), hash(&long)));
    assert_ne!(name, stem(&other));
    assert_eq!(name.split('/').nth(1).unwrap().chars().count(), MAX);
    // Never inside an escape.
    let whole = format!("X.{}{}", "A".repeat(MAX - 12), "/".repeat(5));
    assert_eq!(stem(&whole), format!("X/{}%2F~{}", "A".repeat(MAX - 12), hash(&whole)));
    let cut = format!("X.{}{}", "A".repeat(MAX - 11), "/".repeat(5));
    assert_eq!(stem(&cut), format!("X/{}~{}", "A".repeat(MAX - 11), hash(&cut)));
    // A long prefix is cut; the file name then has the hash.
    let prefix = format!("{}.X", "P".repeat(MAX + 5));
    assert_eq!(stem(&prefix), format!("{}/X~{}", "P".repeat(MAX), hash(&prefix)));
}
