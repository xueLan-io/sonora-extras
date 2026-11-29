//! Sonora 扩展插件（外置分发，独立于核心仓库）。
//!
//! 承载核心程序中具备第三方版权/服务合规风险的三个能力面：
//! 1. `lyrics_*`   —— 在线歌词检索与获取（LRCLIB / 网易云公开接口）
//! 2. `covers_*`   —— 在线封面检索与图片下载（Apple Music / 网易云）
//!
//! （本地解密走独立分发的 qkkdecrypt sidecar，见核心合规文档；本插件
//!   预留 `decrypt_*` 方法位，ABI 版本随之演进。）
//!
//! 与核心通过 C ABI + JSON 信封通信：
//! `sonora_plugin_call(method, request_json) -> {"ok":true,"data":...}`，
//! 失败返回 `{"ok":false,"error":"..."}`。核心不依赖本 crate 编译；
//! 本 dll 缺席时核心按"未安装扩展"降级。
//!
//! ABI v2 额外导出 `sonora_plugin_manifest`，供核心按能力启用/停用；
//! 返回的字符串由核心调用 `sonora_plugin_free` 释放。

use serde_json::Value;
use std::ffi::{c_char, CStr, CString};
mod covers_online;
mod lyrics_online;

/// ABI 版本：核心与插件的方法集或信封格式不兼容时递增。
const ABI_VERSION: u32 = 2;

/// 能力清单必须与核心的过滤字符串一致：
/// 核心用 `lyrics_search` / `cover_search` 判断是否可用，
/// 实际调用方法名为 `lyrics_*` / `covers_*`。
const MANIFEST_JSON: &str = r#"{"name":"sonora-plugins","version":"0.1.0","capabilities":["lyrics_search","lyrics_fetch","cover_search","cover_fetch"]}"#;

fn envelope_ok(data: Value) -> *mut c_char {
    let payload = serde_json::json!({"ok": true, "data": data});
    CString::new(payload.to_string())
        .map(|s| s.into_raw())
        .unwrap_or_else(|_| std::ptr::null_mut())
}

fn envelope_err(message: String) -> *mut c_char {
    let payload = serde_json::json!({"ok": false, "error": message});
    CString::new(payload.to_string())
        .map(|s| s.into_raw())
        .unwrap_or_else(|_| std::ptr::null_mut())
}

fn method_name(method: *const c_char) -> Option<String> {
    if method.is_null() {
        return None;
    }
    unsafe { CStr::from_ptr(method) }
        .to_str()
        .ok()
        .map(str::to_owned)
}

fn request_value(request: *const c_char) -> Option<Value> {
    if request.is_null() {
        return Some(Value::Null);
    }
    let text = unsafe { CStr::from_ptr(request) }.to_str().ok()?;
    serde_json::from_str(text).ok()
}

#[no_mangle]
pub extern "C" fn sonora_plugin_abi() -> u32 {
    ABI_VERSION
}

/// ABI v2 清单。返回堆分配的 C 字符串，核心读取后调用
/// `sonora_plugin_free` 释放；不要返回静态字符串，否则释放会崩溃。
#[no_mangle]
pub extern "C" fn sonora_plugin_manifest() -> *const c_char {
    CString::new(MANIFEST_JSON)
        .map(|value| value.into_raw() as *const c_char)
        .unwrap_or(std::ptr::null())
}

#[no_mangle]
pub extern "C" fn sonora_plugin_name() -> *const c_char {
    b"sonora-plugins\0".as_ptr() as *const c_char
}

/// 统一入口：按 method 分发。所有网络/进程操作都有超时上限。
#[no_mangle]
pub extern "C" fn sonora_plugin_call(method: *const c_char, request: *const c_char) -> *mut c_char {
    let Some(name) = method_name(method) else {
        return envelope_err("插件调用缺少方法名".into());
    };
    let Some(request) = request_value(request) else {
        return envelope_err(format!("{name}：请求不是有效 JSON"));
    };
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match name.as_str() {
        "lyrics_search" => lyrics_online::search(&request),
        "lyrics_fetch" => lyrics_online::fetch(&request),
        "covers_search" => covers_online::search(&request),
        "covers_fetch" => covers_online::fetch(&request),
        other => Err(format!("未知插件方法：{other}")),
    }));
    match outcome {
        Ok(Ok(data)) => envelope_ok(data),
        Ok(Err(error)) => envelope_err(error),
        Err(_) => envelope_err(format!("{name}：插件内部异常，请重试")),
    }
}

/// 释放核心侧持有的返回字符串。
#[no_mangle]
pub extern "C" fn sonora_plugin_free(ptr: *mut c_char) {
    if !ptr.is_null() {
        unsafe { drop(CString::from_raw(ptr)) };
    }
}
