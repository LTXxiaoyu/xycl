use crate::error::{Error, Result};
use std::time::Duration;

/// 统一的 HTTP Agent：带超时与 User-Agent。
pub fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(20))
        .timeout_read(Duration::from_secs(120))
        .timeout_write(Duration::from_secs(30))
        .user_agent(concat!("XYCL/", env!("CARGO_PKG_VERSION")))
        .build()
}

pub fn fetch_string(agent: &ureq::Agent, url: &str) -> Result<String> {
    let resp = agent
        .get(url)
        .call()
        .map_err(|e| Error::Http(format!("{}: {}", url, e)))?;
    let mut body = String::new();
    use std::io::Read;
    resp.into_reader()
        .take(128 * 1024 * 1024)
        .read_to_string(&mut body)
        .map_err(|e| Error::Http(format!("{}: {}", url, e)))?;
    Ok(body)
}

pub fn fetch_json<T: serde::de::DeserializeOwned>(agent: &ureq::Agent, url: &str) -> Result<T> {
    let body = fetch_string(agent, url)?;
    serde_json::from_str::<T>(&body)
        .map_err(|e| Error::Json(format!("{}: {}", url, e)))
}

/// 读取带状态码的响应正文（用于 OAuth 错误解析）。
pub fn read_error_body(resp: ureq::Response) -> String {
    let mut body = String::new();
    use std::io::Read;
    let _ = resp.into_reader().take(1024 * 1024).read_to_string(&mut body);
    body
}
