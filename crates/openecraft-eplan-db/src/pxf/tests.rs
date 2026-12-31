use super::*;
use crate::testing::{database, field, files, inside, object, point, project, properties, text, Row};

fn exported(list: Vec<(String, Vec<u8>)>) -> String {
    export(&files(list)).unwrap()
}

#[test]
fn a_project_is_written_as_the_text_of_its_export() {
    let text = exported(project());
    let at = |part: &str| text.find(part).unwrap_or_else(|| panic!("{part} is missing in {text}"));
    assert!(text.starts_with("<EplanPxfRoot Name=\"Plant\" Type=\"Project\"><ESymLib Name=\"SPECIAL\" ID=\"0\"/><ESymLib Name=\"LIB\" ID=\"1\"/>"));
    // The pages in the order of their numbers, on the sheet of the settings; a record without a page is named.
    assert!(at("<O4 A1=\"4/9\"") < at("<O4 A1=\"4/8\""));
    at("<P11 P11011=\"First &amp; &lt;last&gt;\" P11016=\"F1\"/>");
    at("<P150 P1100=\"A\" P1101=\"F1\"/>");
    at("<O6 A1=\"6/1\"/>");
    at("<O117 A1=\"117/1\"><P11 P22001=\"ACME.1\" P22007=\"ACME\"/></O117>");
    // In a page the drawing comes before the functions.
    assert!(at("<O31 A1=\"31/1\" R401=\"4/9\" A531=\"10/20\" A532=\"30/20\">") < at("<O17 A1=\"17/1\""));
    // Short and long lists stand in one attribute, usual values are there.
    at(" A1261=\"1\" A1262=\"20\" A185=\"x1;x2\" A1263=\"0\"><P150 P20013=\"P\" P20014=\"1\"/><S40x1201 A762=\"100/200\"></S40x1201></O17>");
    at(" A185=\"1;2;;\"");
    // An empty block for the library that is not there, then the symbol in use alone; the free variant 1 keeps its place.
    at("<O46></O46><O46><O20 A1=\"20/5\" A242=\"20\" A241=\"Lamp\"><O45 A1=\"45/1\"");
    at("<S48x823 A861=\"0\" A862=\"0/4\" A863=\"1\"></S48x823>");
    at("</O45><O45/><O45 A1=\"45/2\"");
    assert!(!text.contains("Unused"));
    at("<O21 A1=\"21/1\" A902=\"F1\"><P11 P12033=\"420\" P12034=\"297\"/></O21></EplanPxfRoot>");
}

/// The variant a page asks for and the library does not have is no empty symbol: the reader says that it is missing.
#[test]
fn a_missing_variant_ends_its_symbol() {
    let mut list = project();
    let more = [field(401, &object(4, 9)), field(1261, &[1, 0]), field(1262, &[20, 0]), field(1263, &[1])].concat();
    list.retain(|f| !f.0.starts_with("Function.") && !f.0.starts_with("Blob.") && f.0.contains('/'));
    list.extend(database("", 300, &[("Page", vec![Row::new(4, 9, field(1101, &text("1")))]), ("Function", vec![Row::new(17, 1, more)])]));
    let text = exported(list);
    assert!(text.contains("<O45 A1=\"45/1\"") && !text.contains("<O45/>") && !text.contains("45/2"), "{text}");
}

#[test]
fn a_picture_of_a_page_comes_with_it() {
    let place = [field(401, &object(4, 9)), field(1671, &text("$(IMG)\\Logo.PNG"))].concat();
    let mut list = database("", 300, &[("Page", vec![Row::new(4, 9, field(1101, &text("1")))]), ("Instance", vec![Row::new(91, 1, place)])]);
    list.push(("Images/logo.png".into(), vec![0x89, 0x50]));
    let text = exported(list);
    assert!(text.contains("<ExternalFile Path=\"$(IMG)\\Logo.PNG\" Coding=\"Hex\">8950</ExternalFile>"), "{text}");
}

/// Placements that name each other as their owner stand in no page and end nothing; a record that cannot be read to its
/// end refuses the whole project.
#[test]
fn damaged_records_neither_hang_nor_come_half() {
    let of = |id, owner| Row::new(26, id, field(401, &object(26, owner)));
    let page = || Row::new(4, 9, [field(1101, &text("1")), properties(11, &[(11011, "x")]), inside(1201, 40, &[point(762, 1.0, 2.0)])].concat());
    let text = exported(database("", 300, &[("Page", vec![page()]), ("Instance", vec![of(1, 2), of(2, 1), of(3, 3)])]));
    assert!(text.contains("<O4 ") && !text.contains("<O26"));
    let cut = Row::new(17, 1, field(4999, &[1]));
    assert!(export(&files(database("", 300, &[("Page", vec![page()]), ("Function", vec![cut])]))).is_err());
}

/// Records that stand twice in a damaged file, each inside the one before, are written once: else each level doubles the text.
#[test]
fn a_record_that_stands_twice_is_written_once() {
    let page = Row::new(4, 9, [field(1101, &text("1")), properties(11, &[(11011, "x")])].concat());
    let rows = (0..40u32).flat_map(|n| {
        let owner = if n == 0 { object(4, 9) } else { object(17, n) };
        [(); 2].map(|()| Row::new(17, n + 1, field(401, &owner)))
    });
    let text = exported(database("", 900, &[("Page", vec![page]), ("Function", rows.collect())]));
    assert_eq!(text.matches("<O17 ").count(), 40);
}
