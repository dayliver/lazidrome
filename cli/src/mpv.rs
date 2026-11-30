//! mpv를 자식 프로세스로 띄우고 JSON IPC 소켓으로 조종한다.
//! 소리 내기(디코딩·출력·MPRIS)는 전부 mpv 몫이고, 여기서는 명령만 보낸다.

use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;
use tokio::process::Command;
use tokio::sync::mpsc;

#[derive(Debug)]
pub enum MpvEvent {
    /// observe_property 변화
    Property { name: String, data: Value },
    /// request_id가 붙은 명령의 응답
    Reply { id: u64, data: Value, ok: bool },
    /// 곡 하나가 오류로 끝났다 (열기 실패·오디오 장치 실패 등)
    FileError(String),
    /// mpv 프로세스나 IPC 연결이 끝났다
    Exited,
}

pub struct Mpv {
    tx: mpsc::UnboundedSender<String>,
    next_id: u64,
}

/// 우리가 쓰는 관찰 속성. time-pos는 매 프레임 바뀌어 CPU를 먹으니 관찰하지 않고 1초마다 묻는다.
const OBSERVED: &[&str] = &["pause", "idle-active", "playlist-pos", "duration"];

impl Mpv {
    pub async fn spawn(socket: &Path, events: mpsc::UnboundedSender<MpvEvent>) -> Result<Mpv, String> {
        let _ = std::fs::remove_file(socket);
        let mut child = Command::new("mpv")
            .arg("--idle=yes")
            .arg("--no-video")
            .arg("--no-terminal")
            .arg("--force-window=no")
            .arg("--audio-display=no")
            .arg("--osc=no")
            .arg("--input-default-bindings=no")
            .arg("--no-resume-playback")
            .arg("--save-position-on-quit=no")
            .arg("--ytdl=no")
            .arg("--gapless-audio=weak")
            .arg("--prefetch-playlist=yes")
            .arg("--keep-open=no")
            .arg("--audio-client-name=lazidrome")
            .arg("--title=lazidrome")
            .arg(format!("--input-ipc-server={}", socket.display()))
            // 예: LAZIDROME_MPV_ARGS="--audio-device=pipewire/alsa_output.usb-..."
            .args(std::env::var("LAZIDROME_MPV_ARGS").unwrap_or_default().split_whitespace())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| format!("mpv를 실행하지 못했습니다 (설치되어 있나요? `sudo pacman -S mpv`): {e}"))?;

        let stream = connect_with_retry(socket).await?;
        let (read, mut write) = stream.into_split();
        let (tx, mut rx) = mpsc::unbounded_channel::<String>();

        tokio::spawn(async move {
            while let Some(line) = rx.recv().await {
                if write.write_all(line.as_bytes()).await.is_err() {
                    break;
                }
            }
        });

        let ev = events.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(read).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if let Some(e) = parse_line(&line) {
                    if ev.send(e).is_err() {
                        break;
                    }
                }
            }
            let _ = ev.send(MpvEvent::Exited);
        });

        // 프로세스 핸들은 여기서 붙잡고 있다가, 런타임이 내려가면 drop → kill
        tokio::spawn(async move {
            let _ = child.wait().await;
            let _ = events.send(MpvEvent::Exited);
        });

        let mpv = Mpv { tx, next_id: 1000 };
        for (i, name) in OBSERVED.iter().enumerate() {
            mpv.send_raw(json!({ "command": ["observe_property", i + 1, name] }));
        }
        Ok(mpv)
    }

    fn send_raw(&self, v: Value) {
        let mut line = v.to_string();
        line.push('\n');
        let _ = self.tx.send(line);
    }

    /// request_id를 붙여 보내고 그 id를 돌려준다 (응답 추적용).
    pub fn cmd(&mut self, args: Value) -> u64 {
        self.next_id += 1;
        let id = self.next_id;
        self.send_raw(json!({ "command": args, "request_id": id }));
        id
    }

    pub fn set(&mut self, name: &str, value: Value) -> u64 {
        self.cmd(json!(["set_property", name, value]))
    }

    pub fn get(&mut self, name: &str) -> u64 {
        self.cmd(json!(["get_property", name]))
    }
}

async fn connect_with_retry(socket: &Path) -> Result<UnixStream, String> {
    let path: PathBuf = socket.to_path_buf();
    for _ in 0..100 {
        if let Ok(s) = UnixStream::connect(&path).await {
            return Ok(s);
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    Err(format!("mpv IPC 소켓에 연결하지 못했습니다: {}", path.display()))
}

fn parse_line(line: &str) -> Option<MpvEvent> {
    let v: Value = serde_json::from_str(line).ok()?;
    if v.get("event").and_then(Value::as_str) == Some("property-change") {
        return Some(MpvEvent::Property {
            name: v.get("name")?.as_str()?.to_string(),
            data: v.get("data").cloned().unwrap_or(Value::Null),
        });
    }
    if v.get("event").and_then(Value::as_str) == Some("end-file")
        && v.get("reason").and_then(Value::as_str) == Some("error")
    {
        let err = v.get("file_error").and_then(Value::as_str).unwrap_or("unknown error");
        return Some(MpvEvent::FileError(err.to_string()));
    }
    if let Some(id) = v.get("request_id").and_then(Value::as_u64) {
        return Some(MpvEvent::Reply {
            id,
            ok: v.get("error").and_then(Value::as_str) == Some("success"),
            data: v.get("data").cloned().unwrap_or(Value::Null),
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_property_and_reply() {
        match parse_line(r#"{"event":"property-change","id":1,"name":"pause","data":true}"#) {
            Some(MpvEvent::Property { name, data }) => {
                assert_eq!(name, "pause");
                assert_eq!(data, Value::Bool(true));
            }
            other => panic!("{other:?}"),
        }
        match parse_line(r#"{"request_id":1001,"error":"success","data":12.5}"#) {
            Some(MpvEvent::Reply { id, ok, data }) => {
                assert_eq!(id, 1001);
                assert!(ok);
                assert_eq!(data.as_f64(), Some(12.5));
            }
            other => panic!("{other:?}"),
        }
        assert!(parse_line(r#"{"event":"playback-restart"}"#).is_none());
        match parse_line(r#"{"event":"end-file","reason":"error","playlist_entry_id":2,"file_error":"audio output initialization failed"}"#) {
            Some(MpvEvent::FileError(e)) => assert_eq!(e, "audio output initialization failed"),
            other => panic!("{other:?}"),
        }
        assert!(parse_line(r#"{"event":"end-file","reason":"eof"}"#).is_none());
    }
}
