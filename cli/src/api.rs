//! lazidrome HTTP API (blocking — tokio에서는 spawn_blocking으로 부른다).

use serde::Deserialize;
use serde_json::{Value, json};
use std::time::Duration;

#[derive(Debug, Clone, Default)]
pub struct Track {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration: f64,
    pub volume_pct: f64,
}

#[derive(Clone)]
pub struct Api {
    server: String,
    token: String,
    agent: ureq::Agent,
}

#[derive(Deserialize)]
struct LoginResponse {
    token: String,
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .user_agent(concat!("lazidrome-cli/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

pub fn normalize_server(raw: &str) -> String {
    let s = raw.trim().trim_end_matches('/');
    if s.starts_with("http://") || s.starts_with("https://") {
        s.to_string()
    } else {
        format!("https://{s}")
    }
}

/// 비밀번호로 로그인 — 웹 설정 화면과 같은 /api/auth/login.
pub fn login(server: &str, password: &str) -> Result<String, String> {
    let url = format!("{server}/api/auth/login");
    let mut res = agent()
        .post(&url)
        .config()
        .http_status_as_error(false)
        .build()
        .send_json(json!({ "password": password }))
        .map_err(|e| format!("서버에 연결하지 못했습니다 ({url}): {e}"))?;
    let status = res.status().as_u16();
    if status == 401 {
        return Err("비밀번호가 올바르지 않습니다.".into());
    }
    if status == 429 {
        return Err("로그인 시도가 너무 많습니다. 잠시 후 다시 시도하세요.".into());
    }
    if status != 200 {
        return Err(format!("로그인 실패 (HTTP {status})"));
    }
    let body: LoginResponse = res
        .body_mut()
        .read_json()
        .map_err(|e| format!("응답을 해석하지 못했습니다: {e}"))?;
    Ok(body.token)
}

pub fn encode_component(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn str_of(v: &Value, key: &str) -> String {
    match v.get(key) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

fn track_from(v: &Value) -> Option<Track> {
    let id = str_of(v, "id");
    if id.is_empty() {
        return None;
    }
    Some(Track {
        id,
        title: str_of(v, "title"),
        artist: str_of(v, "artist"),
        album: str_of(v, "albumName"),
        duration: v.get("duration").and_then(Value::as_f64).unwrap_or(0.0),
        volume_pct: v.get("volume_pct").and_then(Value::as_f64).unwrap_or(100.0),
    })
}

impl Api {
    pub fn new(server: &str, token: &str) -> Api {
        Api { server: server.to_string(), token: token.to_string(), agent: agent() }
    }

    pub fn stream_url(&self, track_id: &str) -> String {
        format!("{}/api/stream/{}", self.server, encode_component(track_id))
    }

    pub fn ws_url(&self) -> String {
        let ws = if let Some(rest) = self.server.strip_prefix("https://") {
            format!("wss://{rest}")
        } else if let Some(rest) = self.server.strip_prefix("http://") {
            format!("ws://{rest}")
        } else {
            self.server.clone()
        };
        format!("{ws}/api/playback/ws?token={}", encode_component(&self.token))
    }

    pub fn auth_header(&self) -> String {
        format!("Authorization: Bearer {}", self.token)
    }

    fn get_json(&self, path_and_query: &str) -> Result<Value, String> {
        let url = format!("{}{}", self.server, path_and_query);
        let mut res = self
            .agent
            .get(&url)
            .header("Authorization", &format!("Bearer {}", self.token))
            .call()
            .map_err(|e| format!("GET {path_and_query}: {e}"))?;
        res.body_mut().read_json().map_err(|e| e.to_string())
    }

    fn items(body: &Value) -> Vec<Track> {
        let list = body.get("items").and_then(Value::as_array).or_else(|| body.as_array());
        list.map(|a| a.iter().filter_map(track_from).collect()).unwrap_or_default()
    }

    pub fn tracks_by_ids(&self, ids: &[String]) -> Result<Vec<Track>, String> {
        let mut out = Vec::with_capacity(ids.len());
        for chunk in ids.chunks(100) {
            let joined = chunk.iter().map(|s| encode_component(s)).collect::<Vec<_>>().join(",");
            out.extend(Self::items(&self.get_json(&format!("/api/tracks?ids={joined}"))?));
        }
        Ok(out)
    }

    pub fn search(&self, query: &str, limit: u32) -> Result<Vec<Track>, String> {
        let body = self.get_json(&format!("/api/tracks?q={}&limit={limit}", encode_component(query)))?;
        Ok(Self::items(&body))
    }

    /// 재생 기록. 서버가 "충분히 들었는지" 판단한다 (웹과 같은 엔드포인트).
    pub fn record_play(&self, track_id: &str, peak_sec: f64, device_id: &str, device_name: &str) -> Result<(), String> {
        let url = format!("{}/api/tracks/{}/play", self.server, encode_component(track_id));
        self.agent
            .post(&url)
            .header("Authorization", &format!("Bearer {}", self.token))
            .send_json(json!({
                "position_peak_sec": peak_sec,
                "device_id": device_id,
                "device_name": device_name,
            }))
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_urls() {
        let api = Api::new("https://music.example.com", "a.b.c");
        assert_eq!(api.ws_url(), "wss://music.example.com/api/playback/ws?token=a.b.c");
        assert_eq!(api.stream_url("01H X"), "https://music.example.com/api/stream/01H%20X");
        assert_eq!(normalize_server("music.example.com/"), "https://music.example.com");
    }
}
