//! Rust 侧向宿主推送异步事件的通道。
//!
//! 宿主在启动时注册一个回调；回调收到形如 `{"cb":"onDownloadProgress","args":[...]}`
//! 的 JSON 字符串，并负责在主线程调用 `window.<cb>(...args)`。

use serde_json::Value;
use std::ffi::CString;
use std::os::raw::{c_char, c_void};
use std::sync::Mutex;

/// 宿主事件回调。`event_json` 只在回调调用期间有效。
pub type EventCallback = extern "C" fn(user_data: *mut c_void, event_json: *const c_char);

struct Sink {
    callback: EventCallback,
    user_data: usize,
}

// 回调由宿主保证线程安全（通常自行派发到主线程）。
unsafe impl Send for Sink {}

static SINK: Mutex<Option<Sink>> = Mutex::new(None);

/// 注册/清除事件回调；传 None 清除。
#[no_mangle]
pub extern "C" fn xycl_set_event_callback(callback: Option<EventCallback>, user_data: *mut c_void) {
    let sink = callback.map(|callback| Sink { callback, user_data: user_data as usize });
    if let Ok(mut guard) = SINK.lock() {
        *guard = sink;
    }
}

/// 向宿主推送一个事件。锁只在复制回调信息期间持有，避免回调重入死锁。
pub fn emit(name: &str, args: &[Value]) {
    let payload = serde_json::json!({ "cb": name, "args": args }).to_string();
    let sink = match SINK.lock() {
        Ok(guard) => guard.as_ref().map(|s| (s.callback, s.user_data as *mut c_void)),
        Err(_) => None,
    };
    if let Some((callback, user_data)) = sink {
        if let Ok(text) = CString::new(payload) {
            callback(user_data, text.as_ptr());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex as StdMutex;

    static SEEN: StdMutex<Vec<String>> = StdMutex::new(Vec::new());

    extern "C" fn capture(_data: *mut c_void, json: *const c_char) {
        let text = unsafe { std::ffi::CStr::from_ptr(json) }.to_string_lossy().into_owned();
        SEEN.lock().unwrap().push(text);
    }

    #[test]
    fn emit_reaches_registered_callback() {
        xycl_set_event_callback(Some(capture), std::ptr::null_mut());
        emit("onTest", &[serde_json::json!("a"), serde_json::json!(1)]);
        xycl_set_event_callback(None, std::ptr::null_mut());
        let seen = SEEN.lock().unwrap();
        assert_eq!(seen.last().map(String::as_str), Some(r#"{"args":["a",1],"cb":"onTest"}"#));
    }
}
