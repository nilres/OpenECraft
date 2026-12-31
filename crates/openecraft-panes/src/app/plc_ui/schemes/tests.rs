use super::*;

#[test]
fn a_scheme_is_saved_changed_and_removed_in_one_step_each() {
    let plugins = Plugins::new(Vec::<String>::new());
    let (mut s, _) = super::super::tests::rack();
    let mut form = Form { scheme: AddressScheme { name: "House".into(), input: "X{point:o}".into(), output: "Y{point:o}".into(), ..Default::default() }, ..Default::default() };
    let mut out = PlcOut::default();
    let before = s.prj.clone();
    let args = form.args();
    run(&mut s, &plugins, &mut form, args, &mut out);
    assert_eq!((form.of.as_str(), plc_hw::schemes::all(&s.prj).len()), ("House", 1));
    run(&mut s, &plugins, &mut form, json!({ "name": "House", "remove": true }), &mut out);
    assert!(form.of.is_empty() && form.scheme == AddressScheme::default() && s.prj.address_schemes.is_empty());
    s.undo();
    assert_eq!(s.prj.address_schemes.len(), 1);
    s.undo();
    assert!(*s.prj == before);
    // A name of a built-in scheme is refused and the form stays.
    form.scheme = AddressScheme { name: "iec".into(), input: "X{point}".into(), output: "Y{point}".into(), ..Default::default() };
    let args = form.args();
    run(&mut s, &plugins, &mut form, args, &mut out);
    assert!(form.scheme.name == "iec" && out.told.iter().any(Result::is_err) && s.prj.address_schemes.is_empty());
}
