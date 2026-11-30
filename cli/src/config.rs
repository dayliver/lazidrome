//! ~/.config/lazidrome-cli/config.json — 서버 주소, 로그인 토큰, 기기 식별자.

use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::PathBuf;

pub const DEFAULT_SERVER: &str = "https://lazidrome.hwaryong.com";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    pub server: String,
    pub token: String,
    pub device_id: String,
    pub device_name: String,
}

fn env_dir(var: &str, fallback: &str) -> PathBuf {
    match std::env::var_os(var) {
        Some(v) if !v.is_empty() => PathBuf::from(v),
        _ => PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(fallback),
    }
}

pub fn config_path() -> PathBuf {
    env_dir("XDG_CONFIG_HOME", ".config").join("lazidrome-cli").join("config.json")
}

/// 소켓을 두는 곳. XDG_RUNTIME_DIR(/run/user/UID)이 없으면 /tmp 아래 사용자별 디렉터리.
pub fn runtime_dir() -> PathBuf {
    let base = match std::env::var_os("XDG_RUNTIME_DIR") {
        Some(v) if !v.is_empty() => PathBuf::from(v).join("lazidrome-cli"),
        _ => PathBuf::from(format!("/tmp/lazidrome-cli-{}", unsafe_uid())),
    };
    let _ = fs::create_dir_all(&base);
    let _ = fs::set_permissions(&base, fs::Permissions::from_mode(0o700));
    base
}

fn unsafe_uid() -> String {
    // libc 없이 uid 얻기: /proc/self 소유자
    use std::os::unix::fs::MetadataExt;
    fs::metadata("/proc/self").map(|m| m.uid().to_string()).unwrap_or_else(|_| "user".into())
}

pub fn ctl_socket_path() -> PathBuf {
    runtime_dir().join("ctl.sock")
}

pub fn mpv_socket_path() -> PathBuf {
    runtime_dir().join("mpv.sock")
}

impl Config {
    pub fn load() -> Result<Config, String> {
        let path = config_path();
        let raw = fs::read_to_string(&path)
            .map_err(|_| "로그인 정보가 없습니다. 먼저 `lazidrome-cli login`을 실행하세요.".to_string())?;
        serde_json::from_str(&raw).map_err(|e| format!("{} 를 읽지 못했습니다: {e}", path.display()))
    }

    pub fn save(&self) -> Result<(), String> {
        let path = config_path();
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let body = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        let tmp = path.with_extension("json.tmp");
        {
            // 토큰이 들어 있으니 본인만 읽을 수 있게 (0600)
            let mut f = fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .mode(0o600)
                .open(&tmp)
                .map_err(|e| e.to_string())?;
            f.write_all(body.as_bytes()).map_err(|e| e.to_string())?;
        }
        fs::rename(&tmp, &path).map_err(|e| e.to_string())
    }

    /// JWT payload의 exp (초). 해석 실패 시 None.
    pub fn token_expires_at(&self) -> Option<u64> {
        let payload = self.token.split('.').nth(1)?;
        let bytes = base64url_decode(payload)?;
        let v: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
        v.get("exp")?.as_u64()
    }
}

pub fn new_device_id() -> String {
    let mut s = String::from("cli-");
    for _ in 0..16 {
        s.push(char::from_digit(fastrand::u32(0..16), 16).unwrap());
    }
    s
}

pub fn default_device_name() -> String {
    let host = fs::read_to_string("/etc/hostname")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| std::env::var("HOSTNAME").ok())
        .unwrap_or_else(|| "laptop".into());
    format!("{host} (CLI)")
}

fn base64url_decode(input: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf = 0u32;
    let mut bits = 0;
    for c in input.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'-' | b'+' => 62,
            b'_' | b'/' => 63,
            b'=' => continue,
            _ => return None,
        } as u32;
        buf = (buf << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
            buf &= (1 << bits) - 1;
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_jwt_exp() {
        // {"role":"admin","exp":1893456000}
        let cfg = Config {
            server: String::new(),
            token: "x.eyJyb2xlIjoiYWRtaW4iLCJleHAiOjE4OTM0NTYwMDB9.y".into(),
            device_id: String::new(),
            device_name: String::new(),
        };
        assert_eq!(cfg.token_expires_at(), Some(1893456000));
    }
}
