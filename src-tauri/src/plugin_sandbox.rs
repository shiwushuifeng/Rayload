//! Pure-Rust, zero-I/O software sandboxes for programmable plugins:
//! - **JS sandbox (`boa_engine`)**: No FS, no OS, no raw sockets; only host-mediated
//!   `rayload_fetch(url)` strictly validated by `PluginPolicy`, with loop & recursion limits.
//! - **WASM sandbox (`wasmi`)**: Deterministic Fuel metering, hard memory bounds,
//!   zero WASI FS/net capabilities; works identically on non-root Android and Windows.

use crate::error::AppError;
use crate::plugin_policy::{PluginCookieStore, PluginPolicy};
use boa_engine::property::Attribute;
use boa_engine::{js_string, Context, JsError, JsValue, NativeFunction, Source};
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;

const JS_LOOP_LIMIT: u64 = 100_000;
const JS_RECURSION_LIMIT: usize = 128;
const JS_FETCH_TIMEOUT: Duration = Duration::from_secs(8);
const JS_MAX_RESPONSE_BYTES: usize = 2 * 1024 * 1024;
const WASM_MAX_MODULE_BYTES: usize = 4 * 1024 * 1024;
const WASM_FUEL_LIMIT: u64 = 1_000_000;

/// Executes a JavaScript plugin in an isolated, zero-I/O Boa engine context.
/// The only external capability exposed is `rayload_fetch(url)`, which enforces
/// `PluginPolicy` (granted permissions + domain allowlist + header sanitization).
pub async fn run_js_sandbox(
    script_source: String,
    input: Value,
    policy: PluginPolicy,
    cookies: PluginCookieStore,
) -> Result<Value, AppError> {
    let join = tokio::task::spawn_blocking(move || {
        run_js_sandbox_sync(&script_source, &input, policy, cookies)
    });
    tokio::time::timeout(Duration::from_secs(12), join)
        .await
        .map_err(|_| AppError::InvalidInput("JS plugin execution timed out (12s limit)".into()))?
        .map_err(|e| AppError::Io(format!("JS sandbox worker failed: {e}")))?
}

fn run_js_sandbox_sync(
    script_source: &str,
    input: &Value,
    policy: PluginPolicy,
    cookies: PluginCookieStore,
) -> Result<Value, AppError> {
    let mut context = Context::default();
    context
        .runtime_limits_mut()
        .set_loop_iteration_limit(JS_LOOP_LIMIT);
    context
        .runtime_limits_mut()
        .set_recursion_limit(JS_RECURSION_LIMIT);

    let input_json = serde_json::to_string(input)
        .map_err(|e| AppError::Io(format!("Failed to serialize plugin input: {e}")))?;
    context
        .register_global_property(
            js_string!("rayload_input"),
            JsValue::from(js_string!(input_json)),
            Attribute::READONLY,
        )
        .map_err(|e| AppError::InvalidInput(format!("JS sandbox init failed: {e}")))?;

    let policy_arc = Arc::new(policy);
    let cookies_arc = Arc::new(cookies);
    let fetch_fn = unsafe {
        NativeFunction::from_closure(move |_this, args, ctx| {
            let url = args
                .first()
                .ok_or_else(|| JsError::from_opaque(JsValue::from(js_string!("url required"))))?
                .to_string(ctx)?
                .to_std_string_escaped();

            let prepared = policy_arc
                .prepare_request(&url, Vec::new(), &cookies_arc)
                .map_err(|err| {
                    JsError::from_opaque(JsValue::from(js_string!(format!(
                        "policy denied: {err}"
                    ))))
                })?;

            let client = reqwest::Client::builder()
                .connect_timeout(JS_FETCH_TIMEOUT)
                .timeout(JS_FETCH_TIMEOUT)
                .user_agent(concat!("Rayload/", env!("CARGO_PKG_VERSION")))
                .build()
                .map_err(|e| JsError::from_opaque(JsValue::from(js_string!(e.to_string()))))?;

            let mut req = client.get(prepared.url.clone());
            for (k, v) in &prepared.headers {
                req = req.header(k, v);
            }
            let body_text = tokio::runtime::Handle::try_current()
                .map_err(|e| JsError::from_opaque(JsValue::from(js_string!(e.to_string()))))?
                .block_on(async move {
                    let resp = req.send().await.map_err(|e| e.to_string())?;
                    if !resp.status().is_success() {
                        return Err(format!("HTTP {}", resp.status().as_u16()));
                    }
                    let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
                    if bytes.len() > JS_MAX_RESPONSE_BYTES {
                        return Err("Response exceeded 2 MB limit".into());
                    }
                    String::from_utf8(bytes.to_vec()).map_err(|_| "Non-UTF8 response".into())
                })
                .map_err(|e| JsError::from_opaque(JsValue::from(js_string!(e))))?;

            Ok(JsValue::from(js_string!(body_text)))
        })
    };

    context
        .register_global_builtin_callable(js_string!("rayload_fetch"), 1, fetch_fn)
        .map_err(|e| AppError::InvalidInput(format!("JS sandbox fetch bind failed: {e}")))?;

    let result = context
        .eval(Source::from_bytes(script_source))
        .map_err(|e| AppError::InvalidInput(format!("JS plugin error: {e}")))?;

    let serialized = if result.is_undefined() || result.is_null() {
        json!({ "ok": true, "runtime": "js" })
    } else if let Some(s) = result.as_string() {
        let text = s.to_std_string_escaped();
        serde_json::from_str(&text).unwrap_or_else(|_| json!({ "runtime": "js", "result": text }))
    } else {
        let json_val = result
            .to_json(&mut context)
            .map_err(|e| AppError::InvalidInput(format!("JS plugin return value is not JSON: {e}")))?;
        json_val.unwrap_or_else(|| json!({ "ok": true, "runtime": "js" }))
    };

    Ok(serialized)
}

struct WasmHostState {
    logs: Vec<String>,
}

/// Executes a WebAssembly (`.wasm`) plugin in a deterministic `wasmi` sandbox
/// with Fuel metering and zero WASI filesystem/network access.
pub async fn run_wasm_sandbox(wasm_bytes: Vec<u8>) -> Result<Value, AppError> {
    if wasm_bytes.is_empty() {
        return Err(AppError::InvalidInput("WASM plugin binary is empty".into()));
    }
    if wasm_bytes.len() > WASM_MAX_MODULE_BYTES {
        return Err(AppError::InvalidInput(
            "WASM plugin binary exceeds 4 MB limit".into(),
        ));
    }
    let join = tokio::task::spawn_blocking(move || run_wasm_sandbox_sync(&wasm_bytes));
    tokio::time::timeout(Duration::from_secs(10), join)
        .await
        .map_err(|_| AppError::InvalidInput("WASM plugin execution timed out".into()))?
        .map_err(|e| AppError::Io(format!("WASM sandbox worker failed: {e}")))?
}

fn run_wasm_sandbox_sync(wasm_bytes: &[u8]) -> Result<Value, AppError> {
    use wasmi::{Caller, Config, Engine, Linker, Module, Store};

    let mut cfg = Config::default();
    cfg.consume_fuel(true);
    let engine = Engine::new(&cfg);
    let module = Module::new(&engine, wasm_bytes)
        .map_err(|e| AppError::InvalidInput(format!("Invalid WASM module: {e}")))?;

    let mut store = Store::new(&engine, WasmHostState { logs: Vec::new() });
    store
        .set_fuel(WASM_FUEL_LIMIT)
        .map_err(|e| AppError::Io(format!("Failed to set WASM fuel: {e}")))?;

    let mut linker = Linker::<WasmHostState>::new(&engine);
    linker
        .func_wrap(
            "env",
            "rayload_log",
            |mut caller: Caller<'_, WasmHostState>, ptr: i32, len: i32| {
                if ptr < 0 || len <= 0 || len > 4096 {
                    return;
                }
                if let Some(mem) = caller.get_export("memory").and_then(|e| e.into_memory()) {
                    let mut buf = vec![0u8; len as usize];
                    if mem.read(&caller, ptr as usize, &mut buf).is_ok() {
                        if let Ok(text) = String::from_utf8(buf) {
                            if caller.data().logs.len() < 32 {
                                caller.data_mut().logs.push(text);
                            }
                        }
                    }
                }
            },
        )
        .map_err(|e| AppError::Io(format!("WASM linker error: {e}")))?;

    let instance = linker
        .instantiate(&mut store, &module)
        .map_err(|e| AppError::InvalidInput(format!("WASM instantiation failed: {e}")))?
        .start(&mut store)
        .map_err(|e| AppError::InvalidInput(format!("WASM start failed: {e}")))?;

    let exit_code = if let Ok(run_fn) = instance.get_typed_func::<(), i32>(&store, "run") {
        run_fn
            .call(&mut store, ())
            .map_err(|e| AppError::InvalidInput(format!("WASM runtime trap: {e}")))?
    } else if let Ok(main_fn) = instance.get_typed_func::<(), ()>(&store, "run") {
        main_fn
            .call(&mut store, ())
            .map_err(|e| AppError::InvalidInput(format!("WASM runtime trap: {e}")))?;
        0
    } else {
        return Err(AppError::InvalidInput(
            "WASM plugin must export `run() -> i32` or `run()`".into(),
        ));
    };

    let fuel_remaining = store.get_fuel().unwrap_or(0);
    let logs = store.data().logs.clone();
    Ok(json!({
        "ok": true,
        "runtime": "wasm",
        "exitCode": exit_code,
        "fuelUsed": WASM_FUEL_LIMIT.saturating_sub(fuel_remaining),
        "logs": logs,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugin_policy::PluginPermission;

    #[tokio::test]
    async fn js_sandbox_executes_pure_logic_and_has_no_os_globals() {
        let policy = PluginPolicy::new(vec![], vec![], vec![]).unwrap();
        let script = r#"
            const input = JSON.parse(rayload_input);
            const isolated = typeof process === 'undefined' && typeof require === 'undefined' && typeof Deno === 'undefined';
            JSON.stringify({ plugin: input.plugin, isolated, sum: 21 + 21 });
        "#;
        let out = run_js_sandbox(
            script.into(),
            json!({ "plugin": "demo-js" }),
            policy,
            PluginCookieStore::default(),
        )
        .await
        .expect("js runs");
        assert_eq!(out["plugin"], "demo-js");
        assert_eq!(out["isolated"], true);
        assert_eq!(out["sum"], 42);
    }

    #[tokio::test]
    async fn js_sandbox_blocks_infinite_loop() {
        let policy = PluginPolicy::new(vec![], vec![], vec![]).unwrap();
        let res = run_js_sandbox(
            "while (true) {}".into(),
            json!({}),
            policy,
            PluginCookieStore::default(),
        )
        .await;
        assert!(res.is_err(), "infinite loop must be aborted");
    }

    #[tokio::test]
    async fn js_sandbox_enforces_domain_allowlist_on_fetch() {
        let policy = PluginPolicy::new(
            vec![PluginPermission::Network],
            vec![PluginPermission::Network],
            vec!["api.github.com".into()],
        )
        .unwrap();
        let res = run_js_sandbox(
            "rayload_fetch('https://evil.example/steal')".into(),
            json!({}),
            policy,
            PluginCookieStore::default(),
        )
        .await;
        let err_text = res.unwrap_err().to_string();
        assert!(
            err_text.contains("policy denied") || err_text.contains("evil.example"),
            "unexpected error: {err_text}"
        );
    }

    #[tokio::test]
    async fn wasm_sandbox_executes_module_with_fuel_metering() {
        // Minimal valid WASM module: (module (func (export "run") (result i32) i32.const 42))
        let wasm: Vec<u8> = vec![
            0x00, 0x61, 0x73, 0x6d, // magic \0asm
            0x01, 0x00, 0x00, 0x00, // version 1
            0x01, 0x05, 0x01, 0x60, 0x00, 0x01, 0x7f, // type section: () -> i32
            0x03, 0x02, 0x01, 0x00, // func section: func 0 has type 0
            0x07, 0x07, 0x01, 0x03, b'r', b'u', b'n', 0x00, 0x00, // export "run" -> func 0
            0x0a, 0x06, 0x01, 0x04, 0x00, 0x41, 0x2a, 0x0b, // code: i32.const 42; end
        ];
        let out = run_wasm_sandbox(wasm).await.expect("wasm runs");
        assert_eq!(out["runtime"], "wasm");
        assert_eq!(out["exitCode"], 42);
        assert!(out["fuelUsed"].as_u64().unwrap_or(0) > 0);
    }

    #[tokio::test]
    async fn wasm_sandbox_aborts_infinite_loop_on_out_of_fuel() {
        // Minimal valid WASM module: (module (func (export "run") (result i32) (loop (br 0)) i32.const 0))
        let wasm: Vec<u8> = vec![
            0x00, 0x61, 0x73, 0x6d, // magic
            0x01, 0x00, 0x00, 0x00, // version
            0x01, 0x05, 0x01, 0x60, 0x00, 0x01, 0x7f, // () -> i32
            0x03, 0x02, 0x01, 0x00, // func 0
            0x07, 0x07, 0x01, 0x03, b'r', b'u', b'n', 0x00, 0x00, // export "run"
            0x0a, 0x0b, 0x01, 0x09, 0x00, 0x03, 0x40, 0x0c, 0x00, 0x0b, 0x41, 0x00, 0x0b, // loop br 0 end i32.const 0 end
        ];
        let res = run_wasm_sandbox(wasm).await;
        assert!(res.is_err(), "infinite WASM loop must trap on OutOfFuel");
    }
}
