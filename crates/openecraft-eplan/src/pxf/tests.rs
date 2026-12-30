use super::*;

const EXPORT: &str = r#"<?xml version="1.0"?>
<!-- <O4 A1="4/9"/> -->
<EplanPxfRoot Name="a > b">
 <CAT name="PROJECT"><MOD name="Main"><LEV1 name="Page"><Setting name="Frame"><Val>F&amp;1</Val><Val>F2</Val></Setting></LEV1></MOD></CAT>
 <ESymLib Name="Special" ID="0"/>
 <O14 A1="14/1"><P11 P10011="Press" P10015_1="indexed"/></O14>
 <O4 A1="4/7">
  <O26 A1="26/8"><O17 A1="17/3" A182="0" A185="1;;PE" A186="" A1261="-1" A1262="22" A416="-5" A415="-1.5">
   <S40x1201 A762="120/-3.5"><S39x761 A751="1"/></S40x1201>
   <P11 P10185="4711" P11020="JD" P11022="JD" P20030="6" P20100_1="A&#228;"/>
  </O17></O26>
  <O30 A1="30/4" A411="L" A511="L"/>
 </O4>
 <O76 A1="76/1" A1426="100" A1428="0" A1429="0.5"><S54x1432 A961="2.5"/></O76>
</EplanPxfRoot>"#;

fn values(table: &Table, id: u32, property: u16) -> Vec<&Value> {
    table.get(id).unwrap().props.iter().flatten().filter(|p| p.id == property).map(|p| &p.value).collect()
}

#[test]
fn objects_become_records_of_their_tables() {
    let export = read(EXPORT.as_bytes()).unwrap();
    assert_eq!(export.tables["page.eod"].records.len(), 1);
    let functions = &export.tables["function.eod"];
    let is = |property: u16, value: Value| assert_eq!(values(functions, 3, property), [&value], "{property}");
    is(PAGE, Value::Ref(4, 7));
    is(OWNER, Value::Ref(26, 8));
    is(0xEF4E, Value::Int(22));
    is(SIZE, Value::Int(i64::from((-1.5f32).to_bits() as i32)));
    is(TEXTS, Value::List(vec![(20030, 0, "6".into()), (20100, 1, "A\u{e4}".into())]));
    assert_eq!(values(functions, 3, 0xEB19), ["1", "", "PE"].map(|t| Value::Text(t.into())).iter().collect::<Vec<_>>());
    // Not given, or the usual one.
    assert!(values(functions, 3, 0xEB1A).is_empty() && values(functions, 3, 0xEF4D).is_empty());
    let Value::Object(40, place) = values(functions, 3, 0xEF11)[0] else { panic!() };
    assert!(place.iter().any(|p| p.value == Value::Point(120.0, -3.5)) && place.iter().any(|p| matches!(p.value, Value::Object(39, _))));
    // By layer is no value, but a text may be the letter.
    let drawn = &export.tables["instance.eod"];
    assert!(values(drawn, 4, 0xEBFB).is_empty());
    assert_eq!(values(drawn, 4, 0xEC5F), [&Value::Text("L".into())]);
    // The format of the texts of a layer is its own.
    let layers = &export.tables["layer.eod"];
    assert_eq!((values(layers, 1, 0xEE21), values(layers, 1, 0xEFF5)), (vec![&Value::Float(2.5)], vec![&Value::Float(0.5)]));
}

#[test]
fn settings_project_and_libraries() {
    let export = read(EXPORT.as_bytes()).unwrap();
    assert_eq!(export.settings.into_iter().collect::<Vec<_>>(), [("Main.Page.Frame".to_string(), "F&1".to_string())]);
    assert_eq!(export.info.into_iter().collect::<Vec<_>>(), [("10011".to_string(), "Press".to_string())]);
    assert_eq!(export.libraries, BTreeMap::from([(0, "Special".to_string())]));
}

#[test]
fn references_with_a_number() {
    assert_eq!(value(0xEBC6, Kind::RefWith, "17/12/4"), Value::RefWith(17, 12, 4));
    assert_eq!(value(0xEBC6, Kind::RefWith, "17/12"), Value::Text("17/12".into()));
    assert_eq!((value(1, Kind::U8, "-128"), value(1, Kind::U16, "-15500")), (Value::Int(128), Value::Int(50036)));
}

#[test]
fn broken_exports_say_so() {
    assert!(read(b"<Other/>").unwrap_err().contains("no EPLAN project export"));
    assert!(read(b"\xFF\xFE").unwrap_err().contains("UTF-8"));
    assert!(read(&EXPORT.as_bytes()[..EXPORT.len() - 20]).unwrap_err().contains("not complete"));
    let deep = format!("<EplanPxfRoot>{}", "<a>".repeat(DEPTH));
    assert!(read(deep.as_bytes()).unwrap_err().contains("too many"));
}
