use std::ffi::{CStr, CString};
use std::os::raw::c_char;

/// 返回静态的版本字符串，调用方不得释放。
#[no_mangle]
pub extern "C" fn xycl_core_version() -> *const c_char {
    static VERSION: std::sync::OnceLock<CString> = std::sync::OnceLock::new();
    VERSION
        .get_or_init(|| CString::new(crate::CORE_VERSION).unwrap_or_default())
        .as_ptr()
}

/// 计算离线账号 UUID；返回的字符串需用 `xycl_free_string` 释放。
#[no_mangle]
pub extern "C" fn xycl_offline_uuid(name: *const c_char) -> *mut c_char {
    if name.is_null() {
        return std::ptr::null_mut();
    }
    let name = match unsafe { CStr::from_ptr(name) }.to_str() {
        Ok(s) => s,
        Err(_) => return std::ptr::null_mut(),
    };
    CString::new(crate::auth::offline_uuid(name))
        .map(|s| s.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

/// 释放本库返回的字符串。
#[no_mangle]
pub extern "C" fn xycl_free_string(ptr: *mut c_char) {
    if !ptr.is_null() {
        unsafe {
            drop(CString::from_raw(ptr));
        }
    }
}

/// 以 JSON 请求/响应的方式调用核心；返回的字符串需用 `xycl_free_string` 释放。
///
/// 请求：{"cmd": "version"} 或 {"cmd": "offline_uuid", "name": "Steve"}
#[no_mangle]
pub extern "C" fn xycl_core_call(request_json: *const c_char) -> *mut c_char {
    if request_json.is_null() {
        return std::ptr::null_mut();
    }
    let request = match unsafe { CStr::from_ptr(request_json) }.to_str() {
        Ok(s) => s,
        Err(_) => return std::ptr::null_mut(),
    };
    let reply = handle_call(request);
    CString::new(reply)
        .map(|s| s.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

fn handle_call(input: &str) -> String {
    let request: serde_json::Value = match serde_json::from_str(input) {
        Ok(v) => v,
        Err(e) => return err_json(&e.to_string()),
    };
    let cmd = request.get("cmd").and_then(|v| v.as_str()).unwrap_or("");
    let result: std::result::Result<serde_json::Value, String> = match cmd {
        "version" => Ok(serde_json::json!({"version": crate::CORE_VERSION})),
        "offline_uuid" => {
            let name = request.get("name").and_then(|v| v.as_str()).unwrap_or("");
            if name.is_empty() {
                Err("name is required".to_string())
            } else {
                Ok(serde_json::json!({"uuid": crate::auth::offline_uuid(name)}))
            }
        }
        other => Err(format!("unknown command: {}", other)),
    };
    match result {
        Ok(value) => serde_json::json!({"ok": true, "result": value}).to_string(),
        Err(e) => err_json(&e),
    }
}

fn err_json(message: &str) -> String {
    serde_json::json!({"ok": false, "error": message}).to_string()
}


// ---------- 启动器运行时 ----------

static LAUNCHER: std::sync::OnceLock<std::sync::Arc<crate::launcher::Launcher>> =
    std::sync::OnceLock::new();

fn json_cstring(value: serde_json::Value) -> *mut c_char {
    CString::new(value.to_string())
        .map(|s| s.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

/// 初始化启动器。root 是 .minecraft 目录，config_dir 是启动器数据目录。
/// 返回 JSON：{"ok":true} 或 {"ok":false,"error":"..."}，需用 `xycl_free_string` 释放。
#[no_mangle]
pub extern "C" fn xycl_launcher_init(root: *const c_char, config_dir: *const c_char) -> *mut c_char {
    let parse = |p: *const c_char| -> Option<String> {
        if p.is_null() {
            return None;
        }
        unsafe { CStr::from_ptr(p) }.to_str().ok().map(|s| s.to_string())
    };
    let Some(root) = parse(root) else {
        return json_cstring(serde_json::json!({"ok":false,"error":"root is null"}));
    };
    let Some(config_dir) = parse(config_dir) else {
        return json_cstring(serde_json::json!({"ok":false,"error":"config_dir is null"}));
    };
    match crate::launcher::Launcher::open(root, config_dir) {
        Ok(launcher) => {
            if LAUNCHER.set(launcher).is_err() {
                return json_cstring(serde_json::json!({"ok":false,"error":"already initialized"}));
            }
            json_cstring(serde_json::json!({"ok":true}))
        }
        Err(e) => json_cstring(serde_json::json!({"ok":false,"error":e.to_string()})),
    }
}

/// 调用一个 UI 桥方法。args_json 是 JSON 数组（可为 null）。
/// 返回 {"v": 返回值} 或 {"e": "错误"}，需用 `xycl_free_string` 释放。
#[no_mangle]
pub extern "C" fn xycl_bridge_call(method: *const c_char, args_json: *const c_char) -> *mut c_char {
    let method = if method.is_null() {
        String::new()
    } else {
        unsafe { CStr::from_ptr(method) }.to_str().unwrap_or("").to_string()
    };
    let args_text = if args_json.is_null() {
        String::new()
    } else {
        unsafe { CStr::from_ptr(args_json) }.to_str().unwrap_or("").to_string()
    };
    let Some(launcher) = LAUNCHER.get() else {
        return json_cstring(serde_json::json!({"e":"launcher not initialized"}));
    };
    json_cstring(bridge_reply(launcher, &method, &args_text))
}

/// 纯函数形式的桥调用，便于测试。
pub fn bridge_reply(
    launcher: &crate::launcher::Launcher,
    method: &str,
    args_text: &str,
) -> serde_json::Value {
    let args: Vec<serde_json::Value> = if args_text.trim().is_empty() {
        Vec::new()
    } else {
        match serde_json::from_str(args_text) {
            Ok(serde_json::Value::Array(items)) => items,
            Ok(serde_json::Value::Null) => Vec::new(),
            Ok(_) => return serde_json::json!({"e":"args must be an array"}),
            Err(e) => return serde_json::json!({"e":format!("bad args: {}", e)}),
        }
    };
    if method.is_empty() {
        return serde_json::json!({"e":"method is empty"});
    }
    let value = launcher.call(method, &args);
    serde_json::json!({"v": value})
}

/// 启动器是否已经初始化。
#[no_mangle]
pub extern "C" fn xycl_launcher_ready() -> i32 {
    if LAUNCHER.get().is_some() { 1 } else { 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn call_version() {
        let req = CString::new(r#"{"cmd":"version"}"#).unwrap();
        let p = xycl_core_call(req.as_ptr());
        let s = unsafe { CStr::from_ptr(p) }.to_str().unwrap().to_string();
        xycl_free_string(p);
        assert!(s.contains(crate::CORE_VERSION));
    }

    #[test]
    fn bridge_file_and_account_commands() {
        let base = std::env::temp_dir().join("xycl-ffi-bridge-test");
        let _ = std::fs::remove_dir_all(&base);
        let launcher = crate::launcher::Launcher::open(base.join("game"), base.join("config")).unwrap();
        let saved = bridge_reply(&launcher, "saveFile", r#"["test/a.txt","hello"]"#);
        assert_eq!(saved["v"], serde_json::json!(true));
        let loaded = bridge_reply(&launcher, "readFile", r#"["test/a.txt"]"#);
        assert_eq!(loaded["v"], serde_json::json!("hello"));
        let escape = bridge_reply(&launcher, "readFile", r#"["../outside"]"#);
        assert_eq!(escape["v"], serde_json::json!(""));
        let created = bridge_reply(&launcher, "createAccount", r#"["Steve"]"#);
        let parsed: serde_json::Value = serde_json::from_str(created["v"].as_str().unwrap()).unwrap();
        assert_eq!(parsed["ok"], serde_json::json!(true));
        assert_eq!(parsed["current"], serde_json::json!("Steve"));
        let bad = bridge_reply(&launcher, "createAccount", r#"["   "]"#);
        let parsed: serde_json::Value = serde_json::from_str(bad["v"].as_str().unwrap()).unwrap();
        assert_eq!(parsed["ok"], serde_json::json!(false));
        let bad_args = bridge_reply(&launcher, "readFile", r#"{"a":1}"#);
        assert!(bad_args.get("e").is_some());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn call_offline_uuid() {
        let req = CString::new(r#"{"cmd":"offline_uuid","name":"Steve"}"#).unwrap();
        let p = xycl_core_call(req.as_ptr());
        let s = unsafe { CStr::from_ptr(p) }.to_str().unwrap().to_string();
        xycl_free_string(p);
        assert!(s.contains("5627dd98-e6be-3c21-b8a8-e92344183641"));
    }
}