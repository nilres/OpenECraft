use super::functions::{both_sides, contact, plc_point};
use super::parts::further;
use super::*;

fn pin(number: &str, name: &str, at: Point) -> Pin {
    Pin { at, direction: 0, number: number.into(), name: name.into() }
}

#[test]
fn tags_lose_empty_parts_only() {
    for (from, to) in [("=+-K1", "-K1"), ("=A1+-K1", "=A1-K1"), ("=A1+ST-K1", "=A1+ST-K1"), ("+ST-K1", "+ST-K1"), ("=", "")] {
        assert_eq!(tag(from), to, "{from}");
    }
}

#[test]
fn a_color_code_is_a_color_or_a_print() {
    assert_eq!(color("|GN|&-|YE"), "GN-YE");
    assert_eq!(color("|DB/|WH"), "DB/WH");
    assert_eq!((print_of("&1"), print_of("#7"), print_of("|BK"), print_of("#sw")), ("1".into(), "7".into(), String::new(), String::new()));
}

#[test]
fn names_of_points_are_unique_and_never_those_of_others() {
    let pins = [pin("2", "", (0.0, 0.0)), pin("", "", (1.0, 0.0)), pin("2", "", (2.0, 0.0)), pin("", "", (3.0, 0.0))];
    assert_eq!(pin_names(&pins, &BTreeSet::new()), ["2", "?2", "2#2", "4"]);
    assert_eq!(pin_names(&pins, &BTreeSet::from([3])), ["2", "?2", "2#2", ""]);
}

#[test]
fn numbers_in_names_sort_as_numbers() {
    let mut names = ["10", "PE", "2", "1.10", "1.9"];
    names.sort_by_key(|n| natural(n));
    assert_eq!(names, ["1.9", "1.10", "2", "10", "PE"]);
}

#[test]
fn the_kind_of_a_contact_is_that_of_its_symbol_else_of_its_numbers() {
    let numbers = |n: [&str; 2]| n.map(|n| pin(n, "", (0.0, 0.0)));
    assert_eq!(contact("Hilfskontakt-O", &numbers(["13", "14"])), Some(Contact::Break));
    assert_eq!(contact("", &numbers(["13", "14"])), Some(Contact::Make));
    assert_eq!(contact("", &numbers(["21", "22"])), Some(Contact::Break));
    assert_eq!(contact("", &numbers(["1", "3"])), None);
}

#[test]
fn a_plc_point_needs_its_kind_and_direction() {
    assert_eq!(plc_point("I#|#True#|#0", "332", ""), Some("digital_input"));
    assert_eq!(plc_point("Q#|#False", "", "Analogausgang"), Some("analog_output"));
    assert_eq!(plc_point("Q#|#False", "", ""), None);
    assert_eq!(plc_point("Q", "332", ""), None);
}

#[test]
fn both_sides_of_a_point_are_joined_for_connection_parts_only() {
    let pins = [pin("1", "", (0.0, 0.0)), pin("1", "", (0.0, 10.0)), pin("2", "", (5.0, 0.0)), pin("2", "", (5.0, 10.0))];
    let rows = [(0.0, 0.0, Some(true)), (0.0, 10.0, Some(false)), (5.0, 0.0, Some(true)), (5.0, 10.0, Some(true))];
    assert_eq!(both_sides("=A1-X1", &pins, &rows), [(0, 1)]);
    assert_eq!(both_sides("=A1-T1", &pins, &rows), []);
}

#[test]
fn a_further_part_says_its_quantity_or_not() {
    let p = further("@@V6.1@@2@@AB 12@@<P id=\"T\"><T id=\"EN\">Block</T><T id=\"DE\">Klotz</T></P>@@Maker@@x").unwrap();
    assert_eq!((p.number.as_str(), p.count, p.text.as_str(), p.manufacturer.as_str(), p.more.as_str()), ("AB 12", Some(2), "Klotz", "Maker", "x"));
    let p = further("@@V6.1@@1@@AB@@<P><T id=\"VALVE\">DE</T></P>").unwrap();
    assert_eq!((p.text.as_str(), p.manufacturer.as_str()), ("", ""), "not the code of a language");
    assert_eq!(further("AB 12").unwrap().count, None);
    assert!(further("@@V6.1@@1@@@@").is_none());
}

#[test]
fn points_that_face_each_other_are_joined_through_connectors() {
    let mut w = Wiring::default();
    w.pin((0.0, 0.0), 4);
    w.connector(&[((0.0, 19.0), 1), ((1.0, 20.0), 2)]);
    w.pin((30.0, 20.0), 8);
    w.pin((30.0, 40.0), 8);
    w.finish();
    let way = w.way((0.0, 0.0), (30.0, 20.0)).unwrap();
    assert_eq!(right_angled(&way), [(0.0, 0.0), (0.0, 20.0), (30.0, 20.0)]);
    assert_eq!(w.way((0.0, 0.0), (30.0, 40.0)), None, "nothing leads there");
}

#[test]
fn a_project_is_found_in_any_folder_of_an_archive_but_only_one() {
    let file = |n: &str| (n.to_owned(), vec![1]);
    let files = Files::of_project(vec![file("Ä/Prj/Database\\WSCAD6.db"), file("Ä/Prj/Page.wsELD"), file("other.txt")]).unwrap();
    assert!(files.get("database/wscad6.DB").is_some() && files.get("other.txt").is_none());
    assert_eq!(files.in_root("PAGE.wseld").unwrap().0, "Page.wsELD");
    assert!(files.linked("C:\\x\\page.wseld").is_some());
    assert!(Files::of_project(vec![file("a/Database/WSCAD6.db"), file("b/Database/WSCAD6.db")]).is_err());
    assert!(Files::of_project(vec![file("a.txt")]).is_err());
}

#[test]
fn the_lines_of_a_page_run_between_points_that_face_each_other() {
    let page = openecraft_base::xml::parse(
        r#"<File><SL x="0" y="0"><Pin pos="0 0" dir="4"/></SL><SL x="0" y="20"><Pin pos="0 0" dir="1"/></SL>
        <SL x="50" y="0"><Pin pos="0 0" dir="4"/></SL><CN><polyline points="1,1 2,1"/></CN><CN type="mVL"><polyline points="1,1 2,1"/></CN></File>"#,
    );
    assert_eq!(pages::lines(&page.unwrap()), [vec![(1.0, 1.0), (2.0, 1.0)], vec![(0.0, 0.0), (0.0, 20.0)]]);
}

#[test]
fn a_page_needs_a_page_file() {
    assert!(read_page(b"PK\x03\x04", "a.wsELD").is_err());
}
