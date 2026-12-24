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

/// 国内可用的 GitHub 加速器（按顺序自动切换）。
pub const GITHUB_PROXIES: [&str; 3] = [
    "https://gh-proxy.com/",
    "https://ghfast.top/",
    "https://ghproxy.net/",
];
pub const BMCLAPI: &str = "https://bmclapi2.bangbang93.com/";

fn host_of(url: &str) -> &str {
    let rest = url.split_once("://").map(|(_, r)| r).unwrap_or(url);
    rest.split('/').next().unwrap_or(rest)
}

pub fn is_github_url(url: &str) -> bool {
    let host = host_of(url);
    host == "github.com" || host.ends_with(".githubusercontent.com") || host == "gist.github.com"
}

pub fn is_mojang_url(url: &str) -> bool {
    matches!(
        host_of(url),
        "piston-meta.mojang.com"
            | "launchermeta.mojang.com"
            | "libraries.minecraft.net"
            | "resources.download.minecraft.net"
            | "piston-data.mojang.com"
    )
}

/// BMCLAPI 镜像地址（仅对 Mojang 官方下载地址有意义）。
pub fn bmclapi_url(url: &str) -> Option<String> {
    let rest = if let Some(r) = url.strip_prefix("https://libraries.minecraft.net/") {
        format!("maven/{}", r)
    } else if let Some(r) = url.strip_prefix("https://resources.download.minecraft.net/") {
        format!("assets/{}", r)
    } else if let Some(r) = url.strip_prefix("https://piston-meta.mojang.com/") {
        r.to_string()
    } else {
        return None;
    };
    Some(format!("{}{}", BMCLAPI, rest))
}

/// 按下载源设置给出候选地址：`official` 表示直连（不走加速器）；
/// `bmclapi`/`auto` 表示国内优先（GitHub 用加速器自动切换、Mojang 用 BMCLAPI），
/// 最后的直连地址始终保留作为兜底。
pub fn candidate_urls(url: &str, source: &str) -> Vec<String> {
    let source = source.trim().to_ascii_lowercase();
    let mut out = Vec::new();
    if source != "official" && is_github_url(url) {
        for proxy in GITHUB_PROXIES {
            out.push(format!("{}{}", proxy, url));
        }
    } else if source != "official" && is_mojang_url(url) {
        if let Some(mirror) = bmclapi_url(url) {
            out.push(mirror);
        }
    }
    out.push(url.to_string());
    out
}

/// 生成一次完整下载的尝试序列：加速地址先逐个试，直连地址最多重试 3 次。
pub fn attempt_urls(url: &str, source: &str) -> Vec<String> {
    let source = source.trim().to_ascii_lowercase();
    let mut list = candidate_urls(url, &source);
    let direct = list.last().cloned().unwrap_or_else(|| url.to_string());
    if source == "official" || list.len() == 1 {
        return vec![direct.clone(), direct.clone(), direct];
    }
    list.push(direct.clone());
    list.push(direct);
    list
}

/// 把底层网络错误转成用户可读的提示。
pub fn friendly_error(url: &str, err: &str) -> String {
    let low = err.to_ascii_lowercase();
    if low.contains("timed out") || low.contains("timeout") || low.contains("timedout") {
        format!("下载超时：{}（请检查网络，或在设置里切换 XYCL下载源）", url)
    } else {
        format!("{}: {}", url, err)
    }
}

/// 带候选地址回退的文本抓取。
pub fn fetch_string_with_source(agent: &ureq::Agent, url: &str, source: &str) -> Result<String> {
    let mut last = String::new();
    for candidate in attempt_urls(url, source) {
        match fetch_string(agent, &candidate) {
            Ok(text) => return Ok(text),
            Err(e) => last = e.to_string(),
        }
    }
    Err(Error::Http(friendly_error(url, &last)))
}

pub fn fetch_json_with_source<T: serde::de::DeserializeOwned>(
    agent: &ureq::Agent,
    url: &str,
    source: &str,
) -> Result<T> {
    let body = fetch_string_with_source(agent, url, source)?;
    serde_json::from_str::<T>(&body).map_err(|e| Error::Json(format!("{}: {}", url, e)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn github_urls_use_proxies_unless_direct() {
        let url = "https://github.com/a/b/releases/download/v1/x.zip";
        let accel = candidate_urls(url, "auto");
        assert_eq!(accel.len(), 4);
        assert_eq!(accel[0], format!("https://gh-proxy.com/{}", url));
        assert_eq!(accel[1], format!("https://ghfast.top/{}", url));
        assert_eq!(accel[2], format!("https://ghproxy.net/{}", url));
        assert_eq!(accel[3], url);
        let direct = candidate_urls(url, "official");
        assert_eq!(direct, vec![url.to_string()]);
        let tries = attempt_urls(url, "official");
        assert_eq!(tries.len(), 3);
        let mixed = attempt_urls(url, "bmclapi");
        assert_eq!(mixed.len(), 6);
        assert_eq!(mixed[3], url);
        assert_eq!(mixed[4], url);
        assert_eq!(mixed[5], url);
    }

    #[test]
    fn mojang_urls_map_to_bmclapi() {
        assert_eq!(
            bmclapi_url("https://libraries.minecraft.net/org/lwjgl/a.jar").unwrap(),
            "https://bmclapi2.bangbang93.com/maven/org/lwjgl/a.jar"
        );
        assert_eq!(
            bmclapi_url("https://resources.download.minecraft.net/ab/abcdef").unwrap(),
            "https://bmclapi2.bangbang93.com/assets/ab/abcdef"
        );
        assert_eq!(
            bmclapi_url("https://piston-meta.mojang.com/mc/game/version_manifest_v2.json").unwrap(),
            "https://bmclapi2.bangbang93.com/mc/game/version_manifest_v2.json"
        );
        assert!(bmclapi_url("https://example.com/a").is_none());
        let c = candidate_urls("https://libraries.minecraft.net/x/y.jar", "bmclapi");
        assert_eq!(c[0], "https://bmclapi2.bangbang93.com/maven/x/y.jar");
        assert_eq!(c[1], "https://libraries.minecraft.net/x/y.jar");
        assert_eq!(candidate_urls("https://libraries.minecraft.net/x/y.jar", "official").len(), 1);
    }

    #[test]
    fn timeout_errors_get_a_readable_message() {
        let msg = friendly_error("https://a/b", "Network Error: Connection timed out");
        assert!(msg.starts_with("下载超时"));
        assert!(msg.contains("XYCL下载源"));
        let other = friendly_error("https://a/b", "404");
        assert!(other.contains("404"));
    }
}
