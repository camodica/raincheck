//! Bridge to the Tauri backend through `window.__TAURI__` (withGlobalTauri).
//! Owned by the scaffold.

use raincheck_core::{BackendEvent, RcError, RcResult, EVENT_NAME};
use serde::{de::DeserializeOwned, Serialize};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = ["window", "__TAURI__", "core"], js_name = invoke, catch)]
    async fn tauri_invoke(cmd: &str, args: JsValue) -> Result<JsValue, JsValue>;

    #[wasm_bindgen(js_namespace = ["window", "__TAURI__", "event"], js_name = listen)]
    async fn tauri_listen(event: &str, handler: &Closure<dyn FnMut(JsValue)>) -> JsValue;

    #[wasm_bindgen(js_namespace = ["window", "__TAURI__", "window"], js_name = getCurrentWindow)]
    fn current_window() -> JsValue;
}

/// True when running inside the Tauri webview.
pub fn available() -> bool {
    web_sys::window()
        .map(|w| js_sys::Reflect::has(&w, &JsValue::from_str("__TAURI__")).unwrap_or(false))
        .unwrap_or(false)
}

/// Call a Tauri command. `args` must serialize to a JS object whose keys
/// are the command's camelCase argument names.
pub async fn call<A: Serialize, R: DeserializeOwned>(cmd: &str, args: &A) -> RcResult<R> {
    let ser = serde_wasm_bindgen::Serializer::json_compatible();
    let js_args = args
        .serialize(&ser)
        .map_err(|e| RcError::Io(e.to_string()))?;
    match tauri_invoke(cmd, js_args).await {
        Ok(v) => serde_wasm_bindgen::from_value(v).map_err(|e| RcError::Io(e.to_string())),
        Err(e) => Err(serde_wasm_bindgen::from_value::<RcError>(e.clone())
            .unwrap_or_else(|_| RcError::Io(e.as_string().unwrap_or_else(|| format!("{e:?}"))))),
    }
}

/// Subscribe to backend events for the life of the app.
pub fn listen(f: impl Fn(BackendEvent) + 'static) {
    let cb = Closure::<dyn FnMut(JsValue)>::new(move |ev: JsValue| {
        if let Ok(payload) = js_sys::Reflect::get(&ev, &JsValue::from_str("payload")) {
            if let Ok(e) = serde_wasm_bindgen::from_value::<BackendEvent>(payload) {
                f(e);
            }
        }
    });
    wasm_bindgen_futures::spawn_local(async move {
        let _unlisten = tauri_listen(EVENT_NAME, &cb).await;
        cb.forget();
    });
}

/// Custom title bar actions.
pub fn window_action(action: &str) {
    if !available() {
        return;
    }
    let w = current_window();
    if let Ok(f) = js_sys::Reflect::get(&w, &JsValue::from_str(action)) {
        if let Some(f) = f.dyn_ref::<js_sys::Function>() {
            let _ = f.call0(&w);
        }
    }
}
