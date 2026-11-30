//! 서버 재생 허브(/api/playback/ws) 연결. 끊기면 알아서 다시 붙는다.
//! 메시지 해석·응답은 app이 하고, 여기서는 연결 유지와 JSON 송수신만 맡는다.

use futures_util::{SinkExt, StreamExt};
use serde_json::Value;
use std::time::Duration;
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message;

#[derive(Debug)]
pub enum HubEvent {
    /// 연결됨 — app은 이 송신기로 hello부터 보낸다
    Connected(mpsc::UnboundedSender<String>),
    Message(Value),
    Disconnected,
    /// 토큰 만료·무효 — 재시도해도 소용없다
    Unauthorized,
}

pub fn spawn(ws_url: String, events: mpsc::UnboundedSender<HubEvent>) {
    tokio::spawn(async move {
        let mut backoff = Duration::from_millis(1500);
        loop {
            match tokio_tungstenite::connect_async(ws_url.as_str()).await {
                Ok((stream, _)) => {
                    backoff = Duration::from_millis(1500);
                    let (mut sink, mut source) = stream.split();
                    let (tx, mut rx) = mpsc::unbounded_channel::<String>();
                    if events.send(HubEvent::Connected(tx)).is_err() {
                        return;
                    }
                    let mut unauthorized = false;
                    // 중간 프록시의 idle timeout 방지용 프로토콜 ping
                    let mut keepalive = tokio::time::interval(Duration::from_secs(25));
                    keepalive.tick().await;
                    loop {
                        tokio::select! {
                            out = rx.recv() => match out {
                                Some(text) => {
                                    if sink.send(Message::text(text)).await.is_err() { break; }
                                }
                                None => break,
                            },
                            incoming = source.next() => match incoming {
                                Some(Ok(Message::Text(text))) => {
                                    let Ok(v) = serde_json::from_str::<Value>(text.as_str()) else { continue };
                                    if v.get("type").and_then(Value::as_str) == Some("error")
                                        && v.get("message").and_then(Value::as_str) == Some("unauthorized")
                                    {
                                        unauthorized = true;
                                    }
                                    if events.send(HubEvent::Message(v)).is_err() { return; }
                                }
                                Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                                Some(Ok(_)) => {}
                            },
                            _ = keepalive.tick() => {
                                if sink.send(Message::Ping(Vec::new().into())).await.is_err() { break; }
                            }
                        }
                    }
                    if unauthorized {
                        let _ = events.send(HubEvent::Unauthorized);
                        return;
                    }
                    if events.send(HubEvent::Disconnected).is_err() {
                        return;
                    }
                }
                Err(e) => {
                    let msg = e.to_string();
                    if msg.contains("401") {
                        let _ = events.send(HubEvent::Unauthorized);
                        return;
                    }
                    eprintln!("[hub] 연결 실패: {msg} — {}초 뒤 재시도", backoff.as_secs());
                }
            }
            tokio::time::sleep(backoff).await;
            backoff = (backoff * 2).min(Duration::from_secs(30));
        }
    });
}
