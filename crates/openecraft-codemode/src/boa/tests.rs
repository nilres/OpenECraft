use crate::{
    render_api_dts, render_command_ts, BoaEngine, BudgetKind, CommandBridge, CommandSpec, ExecError, JsEngine, Limits,
};
use openecraft_base::error_kind::{coded, ErrorKind};
use openecraft_base::params::{optional, optional_values, param, param_values, Kind};
use serde_json::{json, Map, Value};
use std::sync::atomic::{AtomicBool, Ordering};

struct MockBridge {
    calls: Vec<(String, Map<String, Value>)>,
    refuse_on: Option<String>,
    fail_on: Option<usize>,
}

impl MockBridge {
    fn new() -> Self {
        MockBridge { calls: Vec::new(), refuse_on: None, fail_on: None }
    }
}

impl CommandBridge for MockBridge {
    fn call(&mut self, name: &str, args: Map<String, Value>) -> Result<Value, String> {
        if self.refuse_on.as_deref() == Some(name) {
            return Err(coded(ErrorKind::Refused, format!("{name} is not allowed")));
        }
        let idx = self.calls.len();
        if self.fail_on == Some(idx) {
            return Err(coded(ErrorKind::NotFound, format!("missing item at call {idx}")));
        }
        self.calls.push((name.to_string(), args.clone()));
        Ok(json!({ "ok": true, "index": idx, "args": args }))
    }
}

fn sample_commands() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            name: "set_terminal".into(),
            help: "Sets terminal properties".into(),
            params: vec![
                param("strip", Kind::Str, "Strip tag"),
                param("terminal", Kind::Str, "Terminal designation"),
                optional("level", Kind::Int, "Terminal level").range(1, 4).default(json!(1)),
            ],
        },
        CommandSpec {
            name: "set_jumper_kind".into(),
            help: "Sets jumper kind".into(),
            params: vec![
                param("strip", Kind::Str, "Strip tag"),
                param_values("kind", "Bridge kind", &["plug_in", "saddle", "wire", "busbar"]),
                optional_values("mode", "Optional mode", &["auto", "manual"]),
                optional("ids", Kind::Ids, "Ids"),
                optional("points", Kind::Points, "Points"),
            ],
        },
        CommandSpec { name: "forbidden_op".into(), help: "Refused op".into(), params: vec![] },
    ]
}

#[test]
fn runs_1000_command_calls_with_logs_and_result() {
    let mut bridge = MockBridge::new();
    let code = r#"
        for (let i = 1; i <= 1000; i++) {
            oec.set_terminal({ strip: "-X1", terminal: String(i), level: 2 });
        }
        console.log("updated", 1000);
        ({ updated: 1000 })
    "#;
    let out = BoaEngine
        .eval(code, &sample_commands(), &mut bridge, &Limits::default(), &|| false)
        .expect("1000-call program should succeed");
    assert_eq!(out.calls, 1000);
    assert_eq!(bridge.calls.len(), 1000);
    assert_eq!(out.result, json!({ "updated": 1000 }));
    assert_eq!(out.logs, vec!["updated 1000"]);
}

#[test]
fn stops_infinite_loop_and_recursion_and_host_call_budget() {
    let mut bridge = MockBridge::new();
    let limits = Limits { max_loop_iterations: 500, max_recursion: 24, max_calls: 5, ..Limits::default() };

    let err = BoaEngine.eval("while (true) {}", &sample_commands(), &mut bridge, &limits, &|| false).unwrap_err();
    assert_eq!(err, ExecError::BudgetExceeded(BudgetKind::LoopIterations));

    let err = BoaEngine
        .eval("function f() { return f(); } f();", &sample_commands(), &mut bridge, &limits, &|| false)
        .unwrap_err();
    assert!(matches!(err, ExecError::BudgetExceeded(BudgetKind::Recursion | BudgetKind::Stack)), "got: {err:?}");

    let err = BoaEngine
        .eval("for (let i = 0; i < 10; i++) oec.set_terminal({ strip: '-X1', terminal: String(i) });", &sample_commands(), &mut bridge, &limits, &|| false)
        .unwrap_err();
    assert_eq!(err, ExecError::BudgetExceeded(BudgetKind::HostCalls));
    assert_eq!(bridge.calls.len(), 5);
}

#[test]
fn cancellation_aborts_even_inside_try_catch() {
    let cancel = AtomicBool::new(false);
    struct CancelAfterTwo<'a>(&'a AtomicBool, usize);
    impl CommandBridge for CancelAfterTwo<'_> {
        fn call(&mut self, _name: &str, _args: Map<String, Value>) -> Result<Value, String> {
            self.1 += 1;
            if self.1 == 2 {
                self.0.store(true, Ordering::Release);
            }
            Ok(json!({ "ok": true }))
        }
    }
    let mut bridge = CancelAfterTwo(&cancel, 0);
    let code = r#"
        for (let i = 0; i < 10; i++) {
            try { oec.set_terminal({ strip: "-X1", terminal: String(i) }); } catch (e) {}
        }
        "should not finish"
    "#;
    let err = BoaEngine
        .eval(code, &sample_commands(), &mut bridge, &Limits::default(), &|| cancel.load(Ordering::Acquire))
        .unwrap_err();
    assert_eq!(err, ExecError::Cancelled);
    assert_eq!(bridge.1, 2);
}

#[test]
fn refused_command_aborts_even_when_caught_in_js() {
    let mut bridge = MockBridge::new();
    bridge.refuse_on = Some("forbidden_op".into());
    let code = r#"
        try { oec.forbidden_op({}); } catch (e) { console.log("swallowed"); }
        "bypassed"
    "#;
    let err = BoaEngine.eval(code, &sample_commands(), &mut bridge, &Limits::default(), &|| false).unwrap_err();
    assert!(matches!(err, ExecError::Refused(_)), "got: {err:?}");
}

#[test]
fn sandbox_is_zero_capability_and_frozen() {
    let mut bridge = MockBridge::new();
    let code = r#"
        let evalBlocked = false;
        try { eval("1+1"); } catch (e) { evalBlocked = true; }
        let fnBlocked = false;
        try { new Function("return 1")(); } catch (e) { fnBlocked = true; }
        let constructorsBlocked = 0;
        for (const f of [function* () {}, async function () {}, async function* () {}, function () {}]) {
            try { f.constructor("return 1"); } catch (e) { constructorsBlocked += 1; }
        }
        ({
            noFetch: typeof fetch === "undefined",
            noProcess: typeof process === "undefined",
            noRequire: typeof require === "undefined",
            noDate: typeof Date === "undefined",
            evalBlocked,
            fnBlocked,
            constructorsBlocked,
            oecFrozen: Object.isFrozen(oec),
            consoleFrozen: Object.isFrozen(console),
        })
    "#;
    let out = BoaEngine.eval(code, &sample_commands(), &mut bridge, &Limits::default(), &|| false).unwrap();
    assert_eq!(
        out.result,
        json!({
            "noFetch": true,
            "noProcess": true,
            "noRequire": true,
            "noDate": true,
            "evalBlocked": true,
            "fnBlocked": true,
            "constructorsBlocked": 4,
            "oecFrozen": true,
            "consoleFrozen": true,
        })
    );
}

#[test]
fn logs_and_result_size_are_bounded() {
    let mut bridge = MockBridge::new();
    let limits = Limits { max_log_bytes: 16, max_result_bytes: 32, ..Limits::default() };

    let out = BoaEngine
        .eval(r#"console.log("0123456789"); console.log("abcdefghij"); "ok""#, &sample_commands(), &mut bridge, &limits, &|| false)
        .unwrap();
    let total_log_bytes: usize = out.logs.iter().map(String::len).sum();
    assert!(total_log_bytes <= 16, "logs exceeded cap: {:?}", out.logs);

    let err = BoaEngine
        .eval(r#""a".repeat(100)"#, &sample_commands(), &mut bridge, &limits, &|| false)
        .unwrap_err();
    assert_eq!(err, ExecError::BudgetExceeded(BudgetKind::ResultSize));
}

#[test]
fn renders_typed_typescript_signatures_from_params() {
    let cmds = sample_commands();
    let ts = render_command_ts(&cmds[1]);
    assert!(ts.contains(r#"kind: "plug_in" | "saddle" | "wire" | "busbar";"#), "{ts}");
    assert!(ts.contains(r#"mode?: "auto" | "manual";"#), "{ts}");
    assert!(ts.contains("ids?: number[];"), "{ts}");
    assert!(ts.contains("points?: [number, number][];"), "{ts}");

    let dts = render_api_dts(&cmds);
    assert!(dts.starts_with("declare const oec: Readonly<{"));
    assert!(dts.contains("range: 1..4 | default: 1"), "{dts}");
}

#[test]
fn cancellation_stops_a_loop_that_calls_no_command() {
    let looks = std::sync::atomic::AtomicUsize::new(0);
    let code = "let n = 0; for (let i = 0; i < 100000; i++) { n += i; } n";
    let mut bridge = MockBridge::new();
    let err = BoaEngine
        .eval(code, &sample_commands(), &mut bridge, &Limits::default(), &|| looks.fetch_add(1, Ordering::AcqRel) >= 3)
        .unwrap_err();
    assert_eq!(err, ExecError::Cancelled);
    assert!(BoaEngine.eval(code, &sample_commands(), &mut bridge, &Limits::default(), &|| false).is_ok());
}
