use super::*;

#[test]
fn blank_start_bytes_are_left_out_and_a_text_is_no_byte() {
    let mut st = Station { name: "PLC1".into(), ..Default::default() };
    let mut form = Form { remote: true, ..Default::default() };
    form.starts[0] = " 4 ".into();
    assert_eq!(form.args(&st), Some(json!({ "station": "PLC1", "input_start": 4, "remote": true })));
    st.kind = StationKind::IoDevice;
    assert_eq!(form.args(&st), Some(json!({ "station": "PLC1", "input_start": 4 })));
    form.starts[3] = "x".into();
    assert_eq!(form.args(&st), None);
}

#[test]
fn a_preview_changes_nothing_and_the_run_is_one_step() {
    let plugins = Plugins::new(Vec::<String>::new());
    let (mut s, _) = super::super::tests::rack();
    let mut form = Form::default();
    let mut out = PlcOut::default();
    let before = s.prj.clone();
    let args = json!({ "station": "PLC1", "input_start": 4 });
    let mut dry = args.clone();
    dry["dry_run"] = true.into();
    run(&mut s, &plugins, &mut form, dry, &mut out);
    assert_eq!(form.preview.as_ref().map(|(of, _, _)| of), Some(&args));
    assert!(*s.prj == before && !s.can_undo() && out.told.is_empty());
    run(&mut s, &plugins, &mut form, args, &mut out);
    assert!(form.preview.is_none() && matches!(out.told.as_slice(), [Ok(_)]));
}
