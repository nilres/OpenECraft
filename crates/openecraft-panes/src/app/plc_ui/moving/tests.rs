use super::*;

#[test]
fn a_move_is_shown_first_and_is_one_step() {
    let plugins = Plugins::new(Vec::<String>::new());
    let mut s = Session::new(openecraft_core::sample::demo_project(), None);
    let all = places(&s.prj);
    let from = all.iter().find(|p| p.symbol.is_some() && !targets(&all, &p.name(), true).is_empty()).unwrap().name();
    assert!(targets(&all, &from, false).iter().all(|p| p.is_free()));
    let to = targets(&all, &from, true)[0].name();
    let mut form = Form { from: [String::new(), from], to: [String::new(), to], ..Default::default() };
    assert_eq!(form.args().map(|a| a["channels"].clone()), Some(true.into()));
    let mut out = PlcOut::default();
    let before = s.prj.clone();
    let args = form.args().unwrap();
    run(&mut s, &plugins, &mut form, args.clone(), &mut out);
    assert!(matches!(out.told.as_slice(), [Err(_)]) && !s.can_undo(), "a point in use is not exchanged unasked");
    form.swap = true;
    let args = form.args().unwrap();
    let mut dry = args.clone();
    dry["dry_run"] = true.into();
    out.told.clear();
    run(&mut s, &plugins, &mut form, dry, &mut out);
    assert_eq!(form.preview.as_ref().map(|(of, _, _)| of), Some(&args));
    assert!(*s.prj == before && !s.can_undo() && out.told.is_empty());
    run(&mut s, &plugins, &mut form, args, &mut out);
    assert!(form.preview.is_none() && form.args().is_none() && matches!(out.told.as_slice(), [Ok(_)]));
    assert!(s.can_undo() && *s.prj != before);
}

/// The pane offers a fail-safe input no ordinary point, and shows why the command refuses one.
#[test]
fn a_fail_safe_point_is_offered_fail_safe_targets_only() {
    let mut prj = openecraft_core::sample::demo_project();
    let first = places(&prj).into_iter().find(|p| p.symbol.is_some() && p.signal == "DI").unwrap();
    prj.put_function_value(first.symbol.unwrap(), "plc.fail_safe", "true");
    let mut s = Session::new(prj, None);
    let all = places(&s.prj);
    let other = all.iter().find(|p| p.symbol.is_some() && p.signal == "DI").unwrap().name();
    assert!(targets(&all, &first.name(), true).is_empty(), "no other point is fail-safe");
    assert!(targets(&all, &other, true).iter().all(|p| p.name() != first.name()));
    let mut form = Form { from: [String::new(), first.name()], to: [String::new(), other], alone: true, swap: true, ..Default::default() };
    let args = form.args().unwrap();
    let mut out = PlcOut::default();
    run(&mut s, &Plugins::new(Vec::<String>::new()), &mut form, args, &mut out);
    assert!(matches!(out.told.as_slice(), [Err(why)] if why.contains("fail-safe")) && !s.can_undo());
}
