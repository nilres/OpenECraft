//! `BoaEngine`: pure-Rust ephemeral JavaScript sandbox implementing [`JsEngine`].

use crate::{BudgetKind, CommandBridge, CommandSpec, ExecError, JsEngine, Limits, ProgramOutput};
use boa_engine::object::ObjectInitializer;
use boa_engine::property::Attribute;
use boa_engine::{js_string, Context, JsArgs, JsError, JsNativeError, JsValue, NativeFunction, Script, Source};
use openecraft_base::error_kind::{kind_of, ErrorKind};
use serde_json::{Map, Value};
use std::cell::RefCell;
use std::future::Future;
use std::pin::pin;
use std::task::{Poll, Waker};

/// Steps of the engine between two looks at the cancel.
const STEPS: u32 = 10_000;

/// Ephemeral Boa JavaScript runtime (ADR 0018).
#[derive(Clone, Copy, Debug, Default)]
pub struct BoaEngine;

struct RunState<'a> {
    bridge: &'a mut dyn CommandBridge,
    cancelled: &'a (dyn Fn() -> bool + Sync),
    limits: Limits,
    calls: usize,
    logs: Vec<String>,
    log_bytes: usize,
    /// Security refusals, cancellations and budget breaches cannot be swallowed by JS `try/catch`.
    fatal: Option<ExecError>,
    last_command_error: Option<ExecError>,
}

/// Stack-scoped pointer into [`RunState`]; valid strictly while `ctx` lives inside [`BoaEngine::eval`].
#[derive(Clone, Copy)]
struct StateHandle(*const RefCell<RunState<'static>>);

impl StateHandle {
    unsafe fn with_mut<R>(self, f: impl FnOnce(&mut RunState<'_>) -> R) -> R {
        let cell: &RefCell<RunState<'_>> = unsafe { &*self.0 };
        let mut guard = cell.borrow_mut();
        f(&mut guard)
    }
}

impl JsEngine for BoaEngine {
    fn eval(
        &self,
        code: &str,
        commands: &[CommandSpec],
        bridge: &mut dyn CommandBridge,
        limits: &Limits,
        cancelled: &(dyn Fn() -> bool + Sync),
    ) -> Result<ProgramOutput, ExecError> {
        if cancelled() {
            return Err(ExecError::Cancelled);
        }

        let mut ctx = Context::default();
        ctx.runtime_limits_mut().set_loop_iteration_limit(limits.max_loop_iterations);
        ctx.runtime_limits_mut().set_recursion_limit(limits.max_recursion);
        ctx.runtime_limits_mut().set_stack_size_limit(limits.max_stack_size);

        harden_globals(&mut ctx)?;

        let state = RefCell::new(RunState {
            bridge,
            cancelled,
            limits: limits.clone(),
            calls: 0,
            logs: Vec::new(),
            log_bytes: 0,
            fatal: None,
            last_command_error: None,
        });
        // SAFETY: `ctx` is dropped before `state` leaves scope, and Boa executes closures
        // synchronously inside `ctx.eval` on this thread only.
        let handle = StateHandle(std::ptr::from_ref(&state).cast::<RefCell<RunState<'static>>>());

        install_console(&mut ctx, handle)?;
        install_oec(&mut ctx, commands, handle)?;

        let eval_res = match Script::parse(Source::from_bytes(code), None, &mut ctx) {
            Ok(script) => run(&script, &mut ctx, cancelled)?,
            Err(err) => Err(err),
        };
        let json_res = match eval_res {
            Ok(val) => Ok(js_to_json(&val, &mut ctx, limits.max_result_bytes)?),
            Err(err) => Err(err),
        };
        drop(ctx);

        let mut st = state.into_inner();
        if let Some(fatal) = st.fatal.take() {
            return Err(fatal);
        }

        match json_res {
            Ok(result) => Ok(ProgramOutput { result, logs: st.logs, calls: st.calls }),
            Err(err) => Err(classify_js_error(err, st.last_command_error.take())),
        }
    }
}

/// Runs `script`, looking at `cancelled` every [`STEPS`] steps: a loop that calls no command stops too. What runs inside a
/// native function (the callback of `forEach`) counts as one step; there the next command call stops it.
fn run(script: &Script, ctx: &mut Context, cancelled: &(dyn Fn() -> bool + Sync)) -> Result<boa_engine::JsResult<JsValue>, ExecError> {
    let mut running = pin!(script.evaluate_async_with_budget(ctx, STEPS));
    let mut task = std::task::Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(result) = running.as_mut().poll(&mut task) {
            return Ok(result);
        }
        if cancelled() {
            return Err(ExecError::Cancelled);
        }
    }
}

/// Removes dynamic code evaluation and non-deterministic clock access from the global scope.
fn harden_globals(ctx: &mut Context) -> Result<(), ExecError> {
    let setup = r#"
        (function() {
            const deny = (name) => function() {
                throw new Error(name + " is disabled in code mode");
            };
            Object.defineProperty(globalThis, "eval", {
                value: deny("eval"),
                writable: false,
                configurable: false,
            });
            if (typeof Function === "function") {
                Object.defineProperty(Function.prototype, "constructor", {
                    value: deny("Function"),
                    writable: false,
                    configurable: false,
                });
            }
            for (const f of [function* () {}, async function () {}, async function* () {}]) {
                Object.defineProperty(Object.getPrototypeOf(f), "constructor", {
                    value: deny("Function"),
                    writable: false,
                    configurable: false,
                });
            }
            Object.defineProperty(globalThis, "Function", {
                value: deny("Function"),
                writable: false,
                configurable: false,
            });
            Object.defineProperty(globalThis, "Date", {
                value: undefined,
                writable: false,
                configurable: false,
            });
        })();
    "#;
    ctx.eval(Source::from_bytes(setup))
        .map(|_| ())
        .map_err(|e| ExecError::Runtime(format!("failed to initialize sandbox: {e}")))
}

fn install_console(ctx: &mut Context, handle: StateHandle) -> Result<(), ExecError> {
    let log_fn = NativeFunction::from_copy_closure(move |_this, args, ctx| {
        let mut parts = Vec::with_capacity(args.len());
        for arg in args {
            let s = match arg.to_string(ctx) {
                Ok(js_s) => js_s.to_std_string_escaped(),
                Err(_) => "<unprintable>".to_string(),
            };
            parts.push(s);
        }
        let line = parts.join(" ");
        unsafe {
            handle.with_mut(|st| {
                let remaining = st.limits.max_log_bytes.saturating_sub(st.log_bytes);
                if remaining == 0 {
                    return;
                }
                let clipped = if line.len() > remaining {
                    let mut end = remaining;
                    while end > 0 && !line.is_char_boundary(end) {
                        end -= 1;
                    }
                    line[..end].to_string()
                } else {
                    line
                };
                st.log_bytes += clipped.len();
                st.logs.push(clipped);
            });
        }
        Ok(JsValue::undefined())
    });

    let console = ObjectInitializer::new(ctx)
        .function(log_fn, js_string!("log"), 0)
        .build();
    ctx.register_global_property(js_string!("console"), console, Attribute::READONLY)
        .map_err(|e| ExecError::Runtime(format!("failed to register console: {e}")))?;
    Ok(())
}

fn invoke_host_command(
    cmd_name: &str,
    arg_val: &JsValue,
    ctx: &mut Context,
    handle: StateHandle,
) -> boa_engine::JsResult<JsValue> {
    let arg_map = parse_command_args(arg_val, ctx)?;
    let call_result = unsafe {
        handle.with_mut(|st| {
            if let Some(fatal) = &st.fatal {
                return Err(JsError::from_native(JsNativeError::error().with_message(fatal.to_string())));
            }
            if (st.cancelled)() {
                st.fatal = Some(ExecError::Cancelled);
                return Err(JsError::from_native(JsNativeError::error().with_message("cancelled")));
            }
            if st.calls >= st.limits.max_calls {
                let err = ExecError::BudgetExceeded(BudgetKind::HostCalls);
                st.fatal = Some(err.clone());
                return Err(JsError::from_native(JsNativeError::error().with_message(err.to_string())));
            }
            let call_index = st.calls;
            st.calls += 1;
            match st.bridge.call(cmd_name, arg_map) {
                Ok(val) => Ok(val),
                Err(msg) => {
                    let kind = kind_of(&msg);
                    if kind == ErrorKind::Refused {
                        let err = ExecError::Refused(msg.clone());
                        st.fatal = Some(err);
                    } else {
                        st.last_command_error = Some(ExecError::CommandFailed {
                            call_index,
                            command: cmd_name.to_string(),
                            kind,
                            message: msg.clone(),
                        });
                    }
                    Err(JsError::from_native(JsNativeError::error().with_message(msg)))
                }
            }
        })
    }?;
    JsValue::from_json(&call_result, ctx)
}

fn install_oec(ctx: &mut Context, commands: &[CommandSpec], handle: StateHandle) -> Result<(), ExecError> {
    let mut init = ObjectInitializer::new(ctx);
    for cmd in commands {
        let cmd_name = cmd.name.clone();
        // SAFETY: `cmd_name` is an owned `String` (no GC-managed JsObject inside) and `handle` is
        // strictly scoped to `BoaEngine::eval` where `ctx` is dropped before `state`.
        let func = unsafe {
            NativeFunction::from_closure(move |_this, args, ctx| {
                invoke_host_command(&cmd_name, args.get_or_undefined(0), ctx, handle)
            })
        };
        init.function(func, js_string!(cmd.name.as_str()), 1);
    }

    let oec_target = init.build();
    let dispatch = NativeFunction::from_copy_closure(move |_this, args, ctx| {
        let name = args.get_or_undefined(0).to_string(ctx)?.to_std_string_escaped();
        invoke_host_command(&name, args.get_or_undefined(1), ctx, handle)
    });

    ctx.register_global_property(js_string!("__oec_target"), oec_target, Attribute::CONFIGURABLE)
        .map_err(|e| ExecError::Runtime(format!("failed to register oec target: {e}")))?;
    ctx.register_global_callable(js_string!("__oec_dispatch"), 2, dispatch)
        .map_err(|e| ExecError::Runtime(format!("failed to register oec dispatch: {e}")))?;
    let wrap = r#"
        (function() {
            const target = Object.freeze(__oec_target);
            const dispatch = __oec_dispatch;
            delete globalThis.__oec_target;
            delete globalThis.__oec_dispatch;
            const proxy = new Proxy(target, {
                get(t, prop, receiver) {
                    if (typeof prop === "string" && !(prop in t)) {
                        return (args) => dispatch(prop, args);
                    }
                    return Reflect.get(t, prop, receiver);
                },
            });
            Object.defineProperty(globalThis, "oec", {
                value: proxy,
                writable: false,
                configurable: false,
            });
            Object.freeze(console);
        })();
    "#;
    ctx.eval(Source::from_bytes(wrap))
        .map_err(|e| ExecError::Runtime(format!("failed to freeze sandbox globals: {e}")))?;
    Ok(())
}

fn parse_command_args(val: &JsValue, ctx: &mut Context) -> boa_engine::JsResult<Map<String, Value>> {
    if val.is_undefined() || val.is_null() {
        return Ok(Map::new());
    }
    let json = val
        .to_json(ctx)?
        .ok_or_else(|| JsNativeError::typ().with_message("command arguments must be a JSON object"))?;
    match json {
        Value::Object(map) => Ok(map),
        _ => Err(JsNativeError::typ().with_message("command arguments must be a JSON object").into()),
    }
}

fn js_to_json(val: &JsValue, ctx: &mut Context, max_bytes: usize) -> Result<Value, ExecError> {
    if val.is_undefined() || val.is_null() {
        return Ok(Value::Null);
    }
    let json = val
        .to_json(ctx)
        .map_err(|e| ExecError::Runtime(format!("result cannot be serialized to JSON: {e}")))?
        .unwrap_or(Value::Null);
    let serialized = serde_json::to_string(&json)
        .map_err(|e| ExecError::Runtime(format!("result JSON serialization failed: {e}")))?;
    if serialized.len() > max_bytes {
        return Err(ExecError::BudgetExceeded(BudgetKind::ResultSize));
    }
    Ok(json)
}

fn classify_js_error(err: JsError, last_cmd_err: Option<ExecError>) -> ExecError {
    let text = err.to_string();
    let lower = text.to_ascii_lowercase();
    if lower.contains("loop iteration") || lower.contains("maximum loop") {
        return ExecError::BudgetExceeded(BudgetKind::LoopIterations);
    }
    if lower.contains("recursion") || lower.contains("recursive") || lower.contains("call stack") {
        return ExecError::BudgetExceeded(BudgetKind::Recursion);
    }
    if lower.contains("stack size") {
        return ExecError::BudgetExceeded(BudgetKind::Stack);
    }
    if lower.starts_with("syntaxerror") {
        return ExecError::Syntax(text);
    }
    if let Some(cmd_err) = last_cmd_err {
        return cmd_err;
    }
    ExecError::Runtime(text)
}

#[cfg(test)]
mod tests;
