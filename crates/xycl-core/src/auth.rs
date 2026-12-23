use crate::error::{Error, Result};
use crate::http;
use md5::{Digest, Md5};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

/// 离线账号 UUID：MD5("OfflinePlayer:" + name)，版本 3、变体 RFC 4122。
pub fn offline_uuid(name: &str) -> String {
    let mut hasher = Md5::new();
    hasher.update(format!("OfflinePlayer:{}", name).as_bytes());
    let digest = hasher.finalize();
    let mut bytes = [0u8; 16];
    bytes.copy_from_slice(&digest);
    bytes[6] = (bytes[6] & 0x0f) | 0x30;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    uuid::Uuid::from_bytes(bytes).hyphenated().to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Account {
    Offline {
        name: String,
        uuid: String,
    },
    Microsoft {
        name: String,
        uuid: String,
        access_token: String,
        refresh_token: Option<String>,
        expires_at: Option<u64>,
    },
}

impl Account {
    pub fn offline(name: &str) -> Self {
        Account::Offline { name: name.to_string(), uuid: offline_uuid(name) }
    }

    pub fn name(&self) -> &str {
        match self {
            Account::Offline { name, .. } => name,
            Account::Microsoft { name, .. } => name,
        }
    }

    pub fn uuid(&self) -> &str {
        match self {
            Account::Offline { uuid, .. } => uuid,
            Account::Microsoft { uuid, .. } => uuid,
        }
    }
}

/// Mojang 公开的 Minecraft 启动器 client id（非机密，用于设备码流程）。
pub const MS_CLIENT_ID: &str = "00000000402b5328";
pub const MS_DEVICE_CODE_URL: &str =
    "https://login.microsoftonline.com/consumers/oauth2/v2.0/devicecode";
pub const MS_TOKEN_URL: &str =
    "https://login.microsoftonline.com/consumers/oauth2/v2.0/token";
pub const MS_SCOPE: &str = "XboxLive.signin offline_access";
pub const XBOX_LIVE_URL: &str = "https://user.auth.xboxlive.com/user/authenticate";
pub const XSTS_URL: &str = "https://xsts.auth.xboxlive.com/xsts/authorize";
pub const MC_LOGIN_URL: &str = "https://api.minecraftservices.com/authentication/login_with_xbox";
pub const MC_PROFILE_URL: &str = "https://api.minecraftservices.com/minecraft/profile";

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct DeviceCode {
    pub device_code: String,
    pub user_code: String,
    pub verification_uri: String,
    #[serde(default)]
    pub expires_in: u64,
    #[serde(default = "default_interval")]
    pub interval: u64,
    #[serde(default)]
    pub message: String,
}

fn default_interval() -> u64 {
    5
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct MsToken {
    pub access_token: String,
    #[serde(default)]
    pub refresh_token: Option<String>,
    #[serde(default)]
    pub expires_in: Option<u64>,
    #[serde(default)]
    pub token_type: Option<String>,
}

fn oauth_post(
    agent: &ureq::Agent,
    url: &str,
    form: &[(&str, &str)],
) -> Result<ureq::Response> {
    match agent.post(url).send_form(form) {
        Ok(resp) => Ok(resp),
        Err(ureq::Error::Status(code, resp)) => {
            let body = http::read_error_body(resp);
            Err(Error::Auth(format!("HTTP {} from {}: {}", code, url, body)))
        }
        Err(e) => Err(Error::Auth(format!("{}: {}", url, e))),
    }
}

/// 第一步：申请设备码，用户到 verification_uri 输入 user_code。
pub fn start_device_code(agent: &ureq::Agent) -> Result<DeviceCode> {
    let resp = oauth_post(
        agent,
        MS_DEVICE_CODE_URL,
        &[("client_id", MS_CLIENT_ID), ("scope", MS_SCOPE)],
    )?;
    resp.into_json::<DeviceCode>()
        .map_err(|e| Error::Auth(format!("device code response: {}", e)))
}

#[derive(Debug, Deserialize)]
struct OAuthError {
    error: String,
    #[serde(default)]
    error_description: String,
}

/// 第二步：阻塞轮询设备码直到用户授权、过期或被拒绝。
pub fn wait_for_token(agent: &ureq::Agent, code: &DeviceCode) -> Result<MsToken> {
    let deadline = Instant::now() + Duration::from_secs(code.expires_in.max(60));
    let mut interval = code.interval.max(1);
    loop {
        let resp = agent.post(MS_TOKEN_URL).send_form(&[
            ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
            ("client_id", MS_CLIENT_ID),
            ("device_code", code.device_code.as_str()),
        ]);
        match resp {
            Ok(resp) => {
                return resp
                    .into_json::<MsToken>()
                    .map_err(|e| Error::Auth(format!("token response: {}", e)));
            }
            Err(ureq::Error::Status(_, resp)) => {
                let body = http::read_error_body(resp);
                let parsed: OAuthError = match serde_json::from_str(&body) {
                    Ok(v) => v,
                    Err(_) => return Err(Error::Auth(format!("token endpoint: {}", body))),
                };
                match parsed.error.as_str() {
                    "authorization_pending" => {}
                    "slow_down" => interval += 5,
                    "expired_token" => return Err(Error::Auth("device code expired".into())),
                    "authorization_declined" | "access_denied" => {
                        return Err(Error::Auth(format!(
                            "authorization declined: {}",
                            parsed.error_description
                        )))
                    }
                    other => {
                        return Err(Error::Auth(format!(
                            "{}: {}",
                            other, parsed.error_description
                        )))
                    }
                }
            }
            Err(e) => return Err(Error::Auth(format!("token request: {}", e))),
        }
        if Instant::now() >= deadline {
            return Err(Error::Auth("device code expired".into()));
        }
        std::thread::sleep(Duration::from_secs(interval));
    }
}

/// 用 refresh token 换取新的 access token（应在同一账号上调用并保存新 refresh token）。
pub fn refresh_token(agent: &ureq::Agent, refresh: &str) -> Result<MsToken> {
    let resp = oauth_post(
        agent,
        MS_TOKEN_URL,
        &[
            ("grant_type", "refresh_token"),
            ("client_id", MS_CLIENT_ID),
            ("refresh_token", refresh),
            ("scope", MS_SCOPE),
        ],
    )?;
    resp.into_json::<MsToken>()
        .map_err(|e| Error::Auth(format!("refresh response: {}", e)))
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct XboxAuth {
    #[serde(rename = "Token")]
    pub token: String,
    #[serde(rename = "DisplayClaims")]
    pub display_claims: XboxClaims,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct XboxClaims {
    #[serde(default)]
    pub xui: Vec<XboxXui>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct XboxXui {
    pub uhs: String,
}

impl XboxAuth {
    pub fn uhs(&self) -> Option<&str> {
        self.display_claims.xui.first().map(|x| x.uhs.as_str())
    }
}

fn post_json<T: serde::de::DeserializeOwned>(
    agent: &ureq::Agent,
    url: &str,
    body: &serde_json::Value,
    what: &str,
) -> Result<T> {
    let resp = agent
        .post(url)
        .set("Accept", "application/json")
        .send_json(body.clone())
        .map_err(|e| Error::Auth(format!("{}: {}", what, e)))?;
    resp.into_json::<T>()
        .map_err(|e| Error::Auth(format!("{} response: {}", what, e)))
}

pub fn xbox_live_authenticate(agent: &ureq::Agent, ms_access_token: &str) -> Result<XboxAuth> {
    let body = serde_json::json!({
        "Properties": {
            "AuthMethod": "RPS",
            "SiteName": "user.auth.xboxlive.com",
            "RpsTicket": format!("d={}", ms_access_token)
        },
        "RelyingParty": "http://auth.xboxlive.com",
        "TokenType": "JWT"
    });
    post_json(agent, XBOX_LIVE_URL, &body, "Xbox Live auth")
}

pub fn xsts_authorize(agent: &ureq::Agent, xbl_token: &str) -> Result<XboxAuth> {
    let body = serde_json::json!({
        "Properties": {
            "SandboxId": "RETAIL",
            "UserTokens": [xbl_token]
        },
        "RelyingParty": "rp://api.minecraftservices.com/",
        "TokenType": "JWT"
    });
    post_json(agent, XSTS_URL, &body, "XSTS authorize")
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct MinecraftToken {
    pub access_token: String,
    #[serde(default)]
    pub expires_in: Option<u64>,
}

pub fn minecraft_login(agent: &ureq::Agent, xsts_token: &str, uhs: &str) -> Result<MinecraftToken> {
    let body = serde_json::json!({
        "identityToken": format!("XBL3.0 x={};{}", uhs, xsts_token)
    });
    post_json(agent, MC_LOGIN_URL, &body, "Minecraft login")
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct MinecraftProfile {
    pub id: String,
    pub name: String,
}

pub fn minecraft_profile(agent: &ureq::Agent, access_token: &str) -> Result<MinecraftProfile> {
    let resp = agent
        .get(MC_PROFILE_URL)
        .set("Authorization", &format!("Bearer {}", access_token))
        .call()
        .map_err(|e| Error::Auth(format!("Minecraft profile: {}", e)))?;
    resp.into_json::<MinecraftProfile>()
        .map_err(|e| Error::Auth(format!("Minecraft profile response: {}", e)))
}

/// 完成微软账号到 Minecraft 账号的完整链路，返回档案与 Minecraft access token。
pub fn finish_microsoft_login(
    agent: &ureq::Agent,
    ms: &MsToken,
) -> Result<(MinecraftProfile, String)> {
    let xbl = xbox_live_authenticate(agent, &ms.access_token)?;
    let xsts = xsts_authorize(agent, &xbl.token)?;
    let uhs = xsts
        .uhs()
        .ok_or_else(|| Error::Auth("XSTS response missing user hash".into()))?;
    let mc = minecraft_login(agent, &xsts.token, uhs)?;
    let profile = minecraft_profile(agent, &mc.access_token)?;
    Ok((profile, mc.access_token))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offline_uuid_matches_name_based_md5() {
        assert_eq!(offline_uuid("Steve"), "5627dd98-e6be-3c21-b8a8-e92344183641");
        assert_eq!(offline_uuid("Steve"), offline_uuid("Steve"));
        assert_ne!(offline_uuid("Steve"), offline_uuid("Alex"));
    }

    #[test]
    fn parses_device_code() {
        let d: DeviceCode = serde_json::from_str(r#"{
          "device_code": "dc", "user_code": "UC", "verification_uri": "https://microsoft.com/link",
          "expires_in": 900, "interval": 5, "message": "go"
        }"#).unwrap();
        assert_eq!(d.user_code, "UC");
        assert_eq!(d.interval, 5);
    }

    #[test]
    fn parses_xbox_response() {
        let x: XboxAuth = serde_json::from_str(r#"{
          "Token": "t", "DisplayClaims": {"xui": [{"uhs": "hash"}]}
        }"#).unwrap();
        assert_eq!(x.uhs(), Some("hash"));
    }
}
