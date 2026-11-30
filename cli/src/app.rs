//! 재생 상태의 중심. 서버 허브·mpv·로컬 제어(ctl) 이벤트를 한 루프에서 처리한다.
//!
//! mpv 재생목록에는 대기열 전체가 아니라 [이전, 현재, 다음] 세 곡만 넣는다.
//! - 다음 곡이 미리 들어 있어 곡 사이가 끊기지 않고(gapless),
//! - playerctl/미디어 키의 next·previous가 mpv 안에서 그대로 동작한다.
//! 곡이 바뀌면(playlist-pos 변화) 새 현재 곡을 기준으로 창을 다시 짠다.
//! 셔플·반복 규칙은 웹 플레이어(stores/player.js)와 같다.

use crate::api::{Api, Track};
use crate::config::Config;
use crate::hub::HubEvent;
use crate::mpv::{Mpv, MpvEvent};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};
use tokio::sync::{mpsc, oneshot};

const STATE_PUSH_EVERY: Duration = Duration::from_millis(2500);
/// 이만큼 멈춰 있으면 "재생 중인 기기" 자리를 내놓는다 — 폰에서 틀면 폰에서 바로 나오도록
const RELEASE_MASTER_AFTER: Duration = Duration::from_secs(5 * 60);
const MAX_QUEUE: usize = 500;
/// 연달아 이만큼 재생에 실패하면 멈춘다 — 그대로 두면 mpv가 대기열을 순식간에 훑으며 서버를 두드린다
const MAX_CONSECUTIVE_ERRORS: u32 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Repeat {
    Off,
    All,
    One,
}

impl Repeat {
    pub fn as_str(self) -> &'static str {
        match self {
            Repeat::Off => "off",
            Repeat::All => "all",
            Repeat::One => "one",
        }
    }
    pub fn parse(s: &str) -> Option<Repeat> {
        match s {
            "off" => Some(Repeat::Off),
            "all" => Some(Repeat::All),
            "one" => Some(Repeat::One),
            _ => None,
        }
    }
    fn cycle(self) -> Repeat {
        match self {
            Repeat::Off => Repeat::All,
            Repeat::All => Repeat::One,
            Repeat::One => Repeat::Off,
        }
    }
}

/// 다음 곡 고르기 — 웹 resolveNextIndex와 같다 (셔플이면 무작위, 단 곡이 여럿이면 같은 곡은 피한다).
pub fn plan_next(len: usize, cur: usize, shuffle: bool, repeat: Repeat) -> Option<usize> {
    if len == 0 {
        return None;
    }
    if shuffle {
        if len == 1 {
            return (repeat == Repeat::All).then_some(0);
        }
        let mut n = fastrand::usize(0..len - 1);
        if n >= cur {
            n += 1;
        }
        return Some(n);
    }
    if cur + 1 < len {
        Some(cur + 1)
    } else if repeat == Repeat::All {
        Some(0)
    } else {
        None
    }
}

/// 이전 곡 — 웹 prev()처럼 맨 앞에서는 맨 뒤로 돈다.
pub fn plan_prev(len: usize, cur: usize) -> Option<usize> {
    if len <= 1 {
        None
    } else if cur == 0 {
        Some(len - 1)
    } else {
        Some(cur - 1)
    }
}

pub enum CtlRequest {
    Line(String, oneshot::Sender<String>),
}

pub struct App {
    cfg: Config,
    api: Api,
    mpv: Mpv,
    hub_tx: Option<mpsc::UnboundedSender<String>>,
    /// 곡 정보를 비동기로 받아오면 여기로 들어온다
    meta_tx: mpsc::UnboundedSender<Vec<Track>>,

    master_id: Option<String>,
    master_name: Option<String>,
    remote_state: Value,

    queue: Vec<String>,
    meta: HashMap<String, Track>,
    cur: Option<usize>,
    shuffle: bool,
    repeat: Repeat,

    paused: bool,
    idle: bool,
    time: f64,
    duration: f64,

    /// mpv 재생목록 위치 → 대기열 인덱스
    window: Vec<usize>,
    cur_pos: usize,
    /// 창을 다시 짜는 중에 보낸 명령들. 다 끝날 때까지 playlist-pos 변화는 무시한다.
    pending: HashSet<u64>,
    reconcile_after_pending: bool,
    reconcile_id: Option<u64>,
    time_id: Option<u64>,

    peak_track: Option<String>,
    peak: f64,

    last_push: Instant,
    inactive_since: Option<Instant>,
    consecutive_errors: u32,
}

impl App {
    pub fn new(cfg: Config, mpv: Mpv, meta_tx: mpsc::UnboundedSender<Vec<Track>>) -> App {
        let api = Api::new(&cfg.server, &cfg.token);
        let mut app = App {
            cfg,
            api,
            mpv,
            hub_tx: None,
            meta_tx,
            master_id: None,
            master_name: None,
            remote_state: Value::Null,
            queue: Vec::new(),
            meta: HashMap::new(),
            cur: None,
            shuffle: false,
            repeat: Repeat::Off,
            paused: false,
            idle: true,
            time: 0.0,
            duration: 0.0,
            window: Vec::new(),
            cur_pos: 0,
            pending: HashSet::new(),
            reconcile_after_pending: false,
            reconcile_id: None,
            time_id: None,
            peak_track: None,
            peak: 0.0,
            last_push: Instant::now(),
            inactive_since: None,
            consecutive_errors: 0,
        };
        // 스트림은 JWT Bearer로 받는다. 명령줄 인자로 넘기면 `ps`에 토큰이 보이니 IPC로 설정.
        let header = app.api.auth_header();
        app.mpv.set("http-header-fields", json!([header]));
        app
    }

    fn me(&self) -> &str {
        &self.cfg.device_id
    }

    fn is_master(&self) -> bool {
        self.master_id.as_deref() == Some(self.me())
    }

    fn is_playing(&self) -> bool {
        self.cur.is_some() && !self.idle && !self.paused
    }

    fn send_hub(&self, v: Value) {
        if let Some(tx) = &self.hub_tx {
            let _ = tx.send(v.to_string());
        }
    }

    // ───────────────────────────── 서버 허브 ─────────────────────────────

    pub fn on_hub(&mut self, ev: HubEvent) {
        match ev {
            HubEvent::Connected(tx) => {
                self.hub_tx = Some(tx);
                let claim = self.is_playing();
                self.send_hub(json!({
                    "type": "hello",
                    "deviceId": self.cfg.device_id,
                    "deviceName": self.cfg.device_name,
                    "claimMaster": claim,
                }));
                eprintln!("[hub] 연결됨 ({})", self.cfg.device_name);
                if claim {
                    self.push_state();
                }
            }
            HubEvent::Disconnected => {
                self.hub_tx = None;
                eprintln!("[hub] 연결 끊김 — 다시 연결합니다");
            }
            HubEvent::Unauthorized => {} // main에서 처리
            HubEvent::Message(msg) => self.on_hub_message(msg),
        }
    }

    fn on_hub_message(&mut self, msg: Value) {
        let ty = msg.get("type").and_then(Value::as_str).unwrap_or("");
        match ty {
            "ping" => self.send_hub(json!({ "type": "pong" })),
            "session" => {
                self.set_master(&msg);
                if let Some(s) = msg.get("state") {
                    self.remote_state = s.clone();
                }
            }
            "state" => {
                if let Some(s) = msg.get("state") {
                    self.remote_state = s.clone();
                }
                if msg.get("masterDeviceId").and_then(Value::as_str).is_some() {
                    self.set_master(&msg);
                }
            }
            "master_changed" => {
                self.set_master(&msg);
                if self.master_id.is_none() {
                    self.remote_state = Value::Null;
                }
                // 다른 기기가 재생을 가져갔으면 여기서는 멈춘다
                if self.master_id.is_some() && !self.is_master() && self.is_playing() {
                    eprintln!("[play] {}(으)로 재생이 넘어가 일시정지", self.master_name.as_deref().unwrap_or("다른 기기"));
                    self.mpv.set("pause", json!(true));
                    self.paused = true;
                }
            }
            "command" => {
                let command = msg.get("command").and_then(Value::as_str).unwrap_or("").to_string();
                let payload = msg.get("payload").cloned().unwrap_or(Value::Null);
                if msg.get("broadcastStop").and_then(Value::as_bool) == Some(true) {
                    if msg.get("fromDeviceId").and_then(Value::as_str) != Some(self.me()) {
                        self.mpv.set("pause", json!(true));
                        self.paused = true;
                    }
                    return;
                }
                let transfer = msg.get("transfer").and_then(Value::as_bool) == Some(true);
                if !(self.is_master() || transfer && command == "playQueue") {
                    return;
                }
                if transfer && command == "playQueue" {
                    if msg.get("fromDeviceId").and_then(Value::as_str) == Some(self.me()) {
                        eprintln!("[play] 재생을 이어받음");
                    } else {
                        let from = msg.get("fromDeviceName").and_then(Value::as_str).unwrap_or("다른 기기");
                        eprintln!("[play] {from}에서 보낸 재생을 이어받음");
                    }
                }
                self.apply_command(&command, &payload);
                // transfer pause는 이미 마스터가 바뀐 뒤라 state를 보내봐야 서버가 버린다
                if self.is_master() {
                    self.push_state();
                }
            }
            "error" => {
                let m = msg.get("message").and_then(Value::as_str).unwrap_or("?");
                eprintln!("[hub] 서버 오류: {m}");
            }
            _ => {}
        }
    }

    fn set_master(&mut self, msg: &Value) {
        self.master_id = msg.get("masterDeviceId").and_then(Value::as_str).map(str::to_string);
        self.master_name = msg.get("masterDeviceName").and_then(Value::as_str).map(str::to_string);
    }

    fn apply_command(&mut self, command: &str, p: &Value) {
        match command {
            "play" => self.play(),
            "pause" => self.pause(),
            "togglePlay" => {
                if self.is_playing() {
                    self.pause()
                } else {
                    self.play()
                }
            }
            "next" => self.next(),
            "prev" => self.prev(),
            "seek" => {
                if let Some(pos) = p.get("position").and_then(Value::as_f64) {
                    self.seek(pos);
                }
            }
            "playAtIndex" => {
                if let Some(i) = p.get("index").and_then(Value::as_u64) {
                    let i = i as usize;
                    if i < self.queue.len() {
                        self.start_at(i, 0.0);
                    }
                }
            }
            "toggleShuffle" => {
                self.shuffle = !self.shuffle;
                self.rebuild(None);
            }
            "toggleRepeat" => {
                self.repeat = self.repeat.cycle();
                self.apply_loop();
                self.rebuild(None);
            }
            "playQueue" => {
                let ids: Vec<String> = p
                    .get("trackIds")
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .filter_map(|v| match v {
                                Value::String(s) => Some(s.clone()),
                                Value::Number(n) => Some(n.to_string()),
                                _ => None,
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                if ids.is_empty() {
                    return;
                }
                let start = p.get("startIndex").and_then(Value::as_u64).unwrap_or(0) as usize;
                let pos = p.get("startPositionSec").and_then(Value::as_f64).unwrap_or(0.0);
                if let Some(s) = p.get("isShuffle").and_then(Value::as_bool) {
                    self.shuffle = s;
                }
                if let Some(r) = p.get("repeatMode").and_then(Value::as_str).and_then(Repeat::parse) {
                    self.repeat = r;
                }
                self.play_queue(ids, start, pos);
            }
            _ => {}
        }
    }

    // ───────────────────────────── 재생 동작 ─────────────────────────────

    pub fn play_queue(&mut self, mut ids: Vec<String>, start: usize, start_pos: f64) {
        ids.truncate(MAX_QUEUE);
        self.flush_play();
        let start = start.min(ids.len().saturating_sub(1));
        self.queue = ids;
        self.fetch_meta();
        self.apply_loop();
        self.start_at(start, start_pos);
    }

    fn start_at(&mut self, idx: usize, start_pos: f64) {
        self.set_current(idx);
        self.time = start_pos;
        self.rebuild(Some(start_pos));
        self.mpv.set("pause", json!(false));
        self.paused = false;
        self.idle = false;
    }

    fn play(&mut self) {
        let Some(cur) = self.cur.or((!self.queue.is_empty()).then_some(0)) else { return };
        if self.idle {
            // 대기열 끝까지 갔거나 아직 아무것도 안 불렀다 — 현재 곡을 처음부터
            self.start_at(cur, 0.0);
        } else {
            self.mpv.set("pause", json!(false));
            self.paused = false;
        }
    }

    fn pause(&mut self) {
        self.mpv.set("pause", json!(true));
        self.paused = true;
    }

    fn next(&mut self) {
        if self.cur.is_none() {
            return;
        }
        if !self.idle && self.cur_pos + 1 < self.window.len() {
            self.mpv.cmd(json!(["playlist-next", "force"]));
            self.mpv.set("pause", json!(false));
            self.paused = false;
        } else if let Some(n) = plan_next(self.queue.len(), self.cur.unwrap(), self.shuffle, self.repeat) {
            self.start_at(n, 0.0);
        } else {
            // 웹처럼: 다음 곡이 없으면 멈춘다
            self.pause();
        }
    }

    fn prev(&mut self) {
        let Some(cur) = self.cur else { return };
        if self.time > 3.0 || self.queue.len() <= 1 {
            self.seek(0.0);
            return;
        }
        if !self.idle && self.cur_pos > 0 {
            self.mpv.cmd(json!(["playlist-prev", "force"]));
            self.mpv.set("pause", json!(false));
            self.paused = false;
        } else if let Some(p) = plan_prev(self.queue.len(), cur) {
            self.start_at(p, 0.0);
        }
    }

    fn seek(&mut self, pos: f64) {
        if self.idle {
            if let Some(cur) = self.cur {
                self.start_at(cur, pos.max(0.0));
            }
            return;
        }
        self.mpv.cmd(json!(["seek", pos.max(0.0), "absolute"]));
        self.time = pos.max(0.0);
    }

    fn apply_loop(&mut self) {
        let v = if self.repeat == Repeat::One { "inf" } else { "no" };
        self.mpv.set("loop-file", json!(v));
    }

    /// 현재 곡을 바꾼다 (mpv는 건드리지 않음). 이전 곡의 재생 기록을 먼저 보낸다.
    fn set_current(&mut self, idx: usize) {
        self.flush_play();
        self.cur = Some(idx);
        self.time = 0.0;
        self.duration = 0.0;
        self.peak = 0.0;
        self.peak_track = self.queue.get(idx).cloned();
        self.apply_gain();
    }

    /// 곡별 볼륨 보정(volume_pct) — 웹과 같은 값을 dB로 바꿔 mpv volume-gain에.
    fn apply_gain(&mut self) {
        let pct = self
            .cur
            .and_then(|i| self.queue.get(i))
            .and_then(|id| self.meta.get(id))
            .map(|t| t.volume_pct)
            .unwrap_or(100.0);
        let db = if pct > 0.0 && (pct - 100.0).abs() > 0.5 {
            (20.0 * (pct / 100.0).log10()).clamp(-40.0, 12.0)
        } else {
            0.0
        };
        self.mpv.set("volume-gain", json!(db));
    }

    /// [이전, 현재, 다음] 창을 다시 짠다.
    /// `replace = Some(start)`: 현재 곡을 새로 불러 start초부터. `None`: 재생 중인 곡은 그대로 두고 앞뒤만 교체.
    fn rebuild(&mut self, replace: Option<f64>) {
        let Some(cur) = self.cur else { return };
        if replace.is_none() && self.idle {
            return; // 불러온 곡이 없다 — 재생할 때 replace로 짠다
        }
        let len = self.queue.len();
        let next = plan_next(len, cur, self.shuffle, self.repeat);
        let prev = plan_prev(len, cur);
        let url = |i: usize| self.api.stream_url(&self.queue[i]);
        let (cur_url, next_url, prev_url) = (url(cur), next.map(url), prev.map(url));

        let mut ids = Vec::new();
        match replace {
            Some(start) if start > 0.5 => {
                ids.push(self.mpv.cmd(json!(["loadfile", cur_url, "replace", -1, format!("start={start}")])))
            }
            Some(_) => ids.push(self.mpv.cmd(json!(["loadfile", cur_url, "replace"]))),
            None => ids.push(self.mpv.cmd(json!(["playlist-clear"]))),
        }
        if let Some(u) = next_url {
            ids.push(self.mpv.cmd(json!(["loadfile", u, "append"])));
        }
        if let Some(u) = prev_url {
            ids.push(self.mpv.cmd(json!(["loadfile", u, "insert-at", 0])));
        }
        self.pending.extend(ids);
        self.reconcile_after_pending = true;

        self.window.clear();
        if let Some(p) = prev {
            self.window.push(p);
        }
        self.cur_pos = self.window.len();
        self.window.push(cur);
        if let Some(n) = next {
            self.window.push(n);
        }
    }

    /// mpv가 다른 항목으로 넘어갔다 (곡 끝·playerctl next/prev 등).
    fn on_playlist_pos(&mut self, pos: i64) {
        if pos < 0 {
            return;
        }
        let pos = pos as usize;
        if pos == self.cur_pos || pos >= self.window.len() {
            return;
        }
        let idx = self.window[pos];
        self.set_current(idx);
        self.cur_pos = pos;
        self.rebuild(None);
        self.push_state_if_master();
    }

    fn flush_play(&mut self) {
        let Some(id) = self.peak_track.take() else { return };
        let peak = std::mem::take(&mut self.peak);
        if peak < 1.0 {
            return;
        }
        let api = self.api.clone();
        let (dev_id, dev_name) = (self.cfg.device_id.clone(), self.cfg.device_name.clone());
        tokio::task::spawn_blocking(move || {
            if let Err(e) = api.record_play(&id, peak, &dev_id, &dev_name) {
                eprintln!("[api] 재생 기록 실패 ({id}): {e}");
            }
        });
    }

    fn fetch_meta(&self) {
        let missing: Vec<String> = self.queue.iter().filter(|id| !self.meta.contains_key(*id)).cloned().collect();
        if missing.is_empty() {
            return;
        }
        let api = self.api.clone();
        let tx = self.meta_tx.clone();
        tokio::task::spawn_blocking(move || match api.tracks_by_ids(&missing) {
            Ok(tracks) => {
                let _ = tx.send(tracks);
            }
            Err(e) => eprintln!("[api] 곡 정보를 가져오지 못했습니다: {e}"),
        });
    }

    pub fn on_meta(&mut self, tracks: Vec<Track>) {
        for t in tracks {
            self.meta.insert(t.id.clone(), t);
        }
        self.apply_gain();
        self.push_state_if_master();
    }

    // ───────────────────────────── mpv 이벤트 ─────────────────────────────

    pub fn on_mpv(&mut self, ev: MpvEvent) {
        match ev {
            MpvEvent::Property { name, data } => match name.as_str() {
                "pause" => {
                    let was_playing = self.is_playing();
                    self.paused = data.as_bool().unwrap_or(false);
                    self.after_play_state_change(was_playing);
                }
                "idle-active" => {
                    let was_playing = self.is_playing();
                    self.idle = data.as_bool().unwrap_or(true);
                    if self.idle && self.cur.is_some() && was_playing {
                        eprintln!("[play] 대기열 끝");
                        self.flush_play();
                    }
                    self.after_play_state_change(was_playing);
                }
                "duration" => {
                    if let Some(d) = data.as_f64() {
                        self.duration = d;
                    }
                }
                "playlist-pos" => {
                    if self.pending.is_empty() {
                        if let Some(p) = data.as_i64() {
                            self.on_playlist_pos(p);
                        }
                    }
                }
                _ => {}
            },
            MpvEvent::Reply { id, data, ok } => {
                if Some(id) == self.time_id {
                    self.time_id = None;
                    if let Some(t) = data.as_f64() {
                        if t > 2.0 {
                            self.consecutive_errors = 0;
                        }
                        self.time = t;
                        if t > self.peak {
                            self.peak = t;
                        }
                    }
                } else if Some(id) == self.reconcile_id {
                    self.reconcile_id = None;
                    if ok {
                        if let Some(p) = data.as_i64() {
                            self.on_playlist_pos(p);
                        }
                    }
                } else if self.pending.remove(&id) && self.pending.is_empty() && self.reconcile_after_pending {
                    // 창 짜는 동안 사용자가 next를 눌렀을 수도 있으니 실제 위치를 확인
                    self.reconcile_after_pending = false;
                    self.reconcile_id = Some(self.mpv.get("playlist-pos"));
                }
            }
            MpvEvent::FileError(err) => self.on_file_error(&err),
            MpvEvent::Exited => {} // main에서 처리
        }
    }

    fn on_file_error(&mut self, err: &str) {
        self.consecutive_errors += 1;
        let audio = err.contains("audio output");
        let id = self.cur.and_then(|i| self.queue.get(i)).cloned().unwrap_or_default();
        eprintln!("[play] 재생 실패 ({id}): {err}");
        if audio || self.consecutive_errors >= MAX_CONSECUTIVE_ERRORS {
            if audio {
                eprintln!("[play] 오디오 장치를 열 수 없어 재생을 멈춥니다. (PipeWire/PulseAudio가 켜져 있는지 확인하세요)");
            } else {
                eprintln!("[play] {MAX_CONSECUTIVE_ERRORS}곡 연속 재생 실패 — 재생을 멈춥니다.");
            }
            self.consecutive_errors = 0;
            self.mpv.cmd(json!(["stop", "keep-playlist"]));
            self.idle = true;
            self.paused = true;
            self.push_state_if_master();
        }
    }

    fn after_play_state_change(&mut self, was_playing: bool) {
        let now_playing = self.is_playing();
        if now_playing == was_playing {
            return;
        }
        // playerctl·미디어 키로 여기서 재생을 시작했다 → 이 기기가 재생 담당이 된다
        if now_playing && !self.is_master() {
            self.send_hub(json!({ "type": "claim_master" }));
            self.master_id = Some(self.cfg.device_id.clone());
            self.master_name = Some(self.cfg.device_name.clone());
        }
        self.push_state_if_master();
    }

    // ───────────────────────────── 주기 작업 ─────────────────────────────

    pub fn on_tick(&mut self) {
        if self.cur.is_some() && !self.idle && self.time_id.is_none() {
            self.time_id = Some(self.mpv.get("time-pos"));
        }
        if !self.is_master() {
            self.inactive_since = None;
            return;
        }
        if self.is_playing() {
            self.inactive_since = None;
            if self.last_push.elapsed() >= STATE_PUSH_EVERY {
                self.push_state();
            }
        } else {
            let since = *self.inactive_since.get_or_insert_with(Instant::now);
            if since.elapsed() >= RELEASE_MASTER_AFTER {
                eprintln!("[hub] 오래 멈춰 있어서 재생 담당을 내려놓음");
                self.release_master();
            }
        }
    }

    fn release_master(&mut self) {
        if self.is_master() {
            self.send_hub(json!({ "type": "release_master" }));
        }
        self.master_id = None;
        self.master_name = None;
        self.inactive_since = None;
    }

    fn push_state_if_master(&mut self) {
        if self.is_master() {
            self.push_state();
        }
    }

    fn state_payload(&self) -> Value {
        let track = self.cur.and_then(|i| self.queue.get(i)).map(|id| {
            let t = self.meta.get(id);
            json!({
                "id": id,
                "title": t.map(|t| t.title.as_str()).unwrap_or(""),
                "artist": t.map(|t| t.artist.as_str()).unwrap_or(""),
                "album": t.map(|t| t.album.as_str()).unwrap_or(""),
            })
        });
        let duration = if self.duration > 0.0 {
            self.duration
        } else {
            self.cur.and_then(|i| self.queue.get(i)).and_then(|id| self.meta.get(id)).map(|t| t.duration).unwrap_or(0.0)
        };
        json!({
            "trackIds": self.queue,
            "currentIndex": self.cur.map(|i| i as i64).unwrap_or(-1),
            "isPlaying": self.is_playing(),
            "currentTime": self.time,
            "duration": duration,
            "isShuffle": self.shuffle,
            "repeatMode": self.repeat.as_str(),
            "track": track,
        })
    }

    fn push_state(&mut self) {
        if self.queue.is_empty() {
            return;
        }
        self.last_push = Instant::now();
        self.send_hub(json!({ "type": "state", "state": self.state_payload() }));
    }

    // ───────────────────────────── 로컬 제어 (ctl) ─────────────────────────────

    pub async fn on_ctl(&mut self, line: &str) -> String {
        let line = line.trim();
        let (cmd, arg) = line.split_once(' ').map(|(a, b)| (a, b.trim())).unwrap_or((line, ""));
        match cmd {
            "status" => self.status_text(),
            "take" => self.ctl_take(),
            "toggle" | "next" | "prev" => self.ctl_control(cmd),
            "play" => self.ctl_play(arg).await,
            _ => format!("알 수 없는 명령: {cmd}"),
        }
    }

    fn ctl_take(&mut self) -> String {
        if self.hub_tx.is_none() {
            return "서버에 연결되어 있지 않습니다.".into();
        }
        match &self.master_id {
            None => "지금 재생 중인 기기가 없습니다.".into(),
            Some(id) if id == self.me() => "이미 이 기기에서 재생 중입니다.".into(),
            Some(_) => {
                self.send_hub(json!({ "type": "transfer", "targetDeviceId": self.cfg.device_id }));
                format!("{}에서 재생을 이어받습니다.", self.master_name.as_deref().unwrap_or("다른 기기"))
            }
        }
    }

    fn ctl_control(&mut self, cmd: &str) -> String {
        let hub_cmd = match cmd {
            "toggle" => "togglePlay",
            "next" => "next",
            _ => "prev",
        };
        if self.is_master() || (self.master_id.is_none() && self.cur.is_some()) {
            if !self.is_master() {
                // 내려놓았던 대기열을 이 기기에서 다시 재생
                self.send_hub(json!({ "type": "claim_master" }));
                self.master_id = Some(self.cfg.device_id.clone());
                self.master_name = Some(self.cfg.device_name.clone());
            }
            self.apply_command(hub_cmd, &Value::Null);
            self.push_state();
            return "OK".into();
        }
        if self.master_id.is_some() && self.hub_tx.is_some() {
            // 다른 기기(폰 등)가 재생 중 — 리모컨으로 동작
            let payload = if hub_cmd == "prev" { json!({ "position": self.remote_time() }) } else { json!({}) };
            self.send_hub(json!({ "type": "command", "command": hub_cmd, "payload": payload }));
            return format!("{}에 보냄", self.master_name.as_deref().unwrap_or("재생 중인 기기"));
        }
        "재생 중인 기기가 없습니다.".into()
    }

    async fn ctl_play(&mut self, query: &str) -> String {
        if query.is_empty() {
            return "검색어를 입력하세요: lazidrome-cli play <검색어>".into();
        }
        let api = self.api.clone();
        let q = query.to_string();
        let found = tokio::task::spawn_blocking(move || api.search(&q, 50)).await;
        let tracks = match found {
            Ok(Ok(t)) if !t.is_empty() => t,
            Ok(Ok(_)) => return format!("'{query}' 검색 결과가 없습니다."),
            Ok(Err(e)) => return format!("검색 실패: {e}"),
            Err(e) => return format!("검색 실패: {e}"),
        };
        let first = format!("{} - {}", tracks[0].artist, tracks[0].title);
        let count = tracks.len();
        let ids: Vec<String> = tracks.iter().map(|t| t.id.clone()).collect();
        for t in tracks {
            self.meta.insert(t.id.clone(), t);
        }
        if !self.is_master() {
            self.send_hub(json!({ "type": "claim_master" }));
            self.master_id = Some(self.cfg.device_id.clone());
            self.master_name = Some(self.cfg.device_name.clone());
        }
        self.shuffle = false;
        self.play_queue(ids, 0, 0.0);
        self.push_state();
        format!("▶ {first} (검색 결과 {count}곡)")
    }

    fn remote_time(&self) -> f64 {
        self.remote_state.get("currentTime").and_then(Value::as_f64).unwrap_or(0.0)
    }

    pub fn status_text(&self) -> String {
        let conn = if self.hub_tx.is_some() { "" } else { " (서버 연결 끊김)" };
        if self.is_master() {
            let Some(id) = self.cur.and_then(|i| self.queue.get(i)) else {
                return format!("대기 중{conn}");
            };
            let (artist, title) = self
                .meta
                .get(id)
                .map(|t| (t.artist.as_str(), t.title.as_str()))
                .unwrap_or(("", id.as_str()));
            let icon = if self.is_playing() { "▶" } else { "⏸" };
            return format!(
                "{icon} {artist} - {title}  [{} / {}] · 이 기기{conn}",
                fmt_time(self.time),
                fmt_time(self.duration)
            );
        }
        if let Some(name) = &self.master_name {
            let t = self.remote_state.get("track");
            let get = |k: &str| t.and_then(|t| t.get(k)).and_then(Value::as_str).unwrap_or("");
            let playing = self.remote_state.get("isPlaying").and_then(Value::as_bool).unwrap_or(false);
            let icon = if playing { "▶" } else { "⏸" };
            return format!("{icon} {} - {} · {name}에서 재생 중{conn}", get("artist"), get("title"));
        }
        format!("대기 중 — 재생 중인 기기 없음{conn}")
    }

    /// 종료 직전: 재생 기록을 보내고 재생 담당을 내려놓는다.
    pub async fn shutdown(&mut self) {
        if let Some(id) = self.peak_track.take() {
            let peak = self.peak;
            if peak >= 1.0 {
                let api = self.api.clone();
                let (d, n) = (self.cfg.device_id.clone(), self.cfg.device_name.clone());
                let job = tokio::task::spawn_blocking(move || api.record_play(&id, peak, &d, &n));
                let _ = tokio::time::timeout(Duration::from_secs(3), job).await;
            }
        }
        self.release_master();
        // 메시지가 실제로 나갈 틈을 준다
        tokio::time::sleep(Duration::from_millis(150)).await;
    }
}

fn fmt_time(sec: f64) -> String {
    let s = sec.max(0.0) as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn next_follows_web_rules() {
        assert_eq!(plan_next(3, 0, false, Repeat::Off), Some(1));
        assert_eq!(plan_next(3, 2, false, Repeat::Off), None);
        assert_eq!(plan_next(3, 2, false, Repeat::All), Some(0));
        assert_eq!(plan_next(0, 0, false, Repeat::All), None);
        assert_eq!(plan_next(1, 0, true, Repeat::Off), None);
        for _ in 0..50 {
            let n = plan_next(4, 2, true, Repeat::Off).unwrap();
            assert!(n < 4 && n != 2);
        }
    }

    #[test]
    fn prev_wraps_like_web() {
        assert_eq!(plan_prev(3, 0), Some(2));
        assert_eq!(plan_prev(3, 2), Some(1));
        assert_eq!(plan_prev(1, 0), None);
    }

    #[test]
    fn repeat_cycles() {
        assert_eq!(Repeat::Off.cycle(), Repeat::All);
        assert_eq!(Repeat::All.cycle(), Repeat::One);
        assert_eq!(Repeat::One.cycle(), Repeat::Off);
    }
}
