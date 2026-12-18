//! LCU WebSocket event subscription.
//!
//! The client speaks a WAMP-like protocol carried as JSON arrays:
//! outbound subscribe is `[5, "OnJsonApiEvent"]` and every event arrives as
//! `[8, "OnJsonApiEvent", {"data": ..., "eventType": "Update", "uri": "/..."}]`.
//! Same endpoint as LeagueAkari: `wss://127.0.0.1:{port}` with Basic auth.

use std::net::{SocketAddr, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use flume::Sender;
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Connector, Message, WebSocket, client_tls_with_config};

use crate::discovery::ClientInfo;
use crate::service::ServiceCmd;

/// What the listener reports back to the worker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WsEventKind {
    /// Handshake succeeded and `OnJsonApiEvent` was subscribed.
    Connected,
    /// Socket closed or failed; the listener keeps retrying in the background.
    Disconnected,
    /// `/lol-gameflow/v1/gameflow-phase` changed to this raw phase string.
    GameflowPhase(String),
    /// `/lol-gameflow/v1/session` changed (lobby, matchmaking, ready check…).
    SessionUpdate,
    /// `/lol-champ-select/v1/session` changed.
    ChampSelectUpdate,
    /// `/lol-matchmaking/v1/ready-check` changed; used for auto-accept.
    ReadyCheck,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WsEvent {
    /// Incremented whenever the client address changes; stale events are dropped.
    pub generation: u64,
    pub kind: WsEventKind,
}

const SUBSCRIBE: &str = "[5,\"OnJsonApiEvent\"]";

/// Parse one text frame into the small set of events the app cares about.
/// Anything else (unrelated URIs, malformed frames) returns `None`.
pub fn parse_event_message(text: &str) -> Option<WsEventKind> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    let parts = value.as_array()?;
    if parts.len() < 3 || parts.first()?.as_i64()? != 8 || parts.get(1)?.as_str()? != "OnJsonApiEvent" {
        return None;
    }
    let payload = parts.get(2)?;
    let uri = payload.get("uri")?.as_str()?;
    match uri {
        "/lol-gameflow/v1/gameflow-phase" => {
            let phase = payload.get("data").and_then(serde_json::Value::as_str).unwrap_or("None");
            Some(WsEventKind::GameflowPhase(phase.to_owned()))
        }
        "/lol-gameflow/v1/session" => Some(WsEventKind::SessionUpdate),
        "/lol-champ-select/v1/session" => Some(WsEventKind::ChampSelectUpdate),
        "/lol-matchmaking/v1/ready-check" => Some(WsEventKind::ReadyCheck),
        _ => None,
    }
}

/// Minimal Base64 for the `Authorization: Basic` header (no extra dependency).
fn basic_auth(token: &str) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let input = format!("riot:{token}");
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = u32::from(*chunk.get(1).unwrap_or(&0));
        let b2 = u32::from(*chunk.get(2).unwrap_or(&0));
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        out.push(if chunk.len() > 1 { TABLE[((triple >> 6) & 0x3F) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[(triple & 0x3F) as usize] as char } else { '=' });
    }
    out
}

type LcuSocket = WebSocket<MaybeTlsStream<TcpStream>>;

fn connect(info: &ClientInfo) -> Result<LcuSocket, String> {
    let addr: SocketAddr = ([127, 0, 0, 1], info.port).into();
    let stream = TcpStream::connect_timeout(&addr, Duration::from_millis(1_200)).map_err(|e| e.to_string())?;
    let _ = stream.set_nodelay(true);
    // A pre-built Request does not get the WebSocket handshake headers injected,
    // so add them explicitly (the key must be a random 16-byte nonce in Base64).
    let request = tungstenite::http::Request::builder()
        .uri(format!("wss://127.0.0.1:{}/", info.port))
        .header("Host", format!("127.0.0.1:{}", info.port))
        .header("Connection", "Upgrade")
        .header("Upgrade", "websocket")
        .header("Sec-WebSocket-Version", "13")
        .header("Sec-WebSocket-Key", tungstenite::handshake::client::generate_key())
        .header("Authorization", format!("Basic {}", basic_auth(&info.token)))
        .body(())
        .map_err(|e| e.to_string())?;
    let tls = native_tls::TlsConnector::builder()
        .danger_accept_invalid_certs(true)
        .danger_accept_invalid_hostnames(true)
        .build()
        .map_err(|e| e.to_string())?;
    let (mut socket, _response) = client_tls_with_config(request, stream, None, Some(Connector::NativeTls(tls)))
        .map_err(|e| e.to_string())?;
    socket.send(Message::text(SUBSCRIBE)).map_err(|e| e.to_string())?;
    Ok(socket)
}

/// Spawn a listener thread. It reconnects on its own until `cancel` is set,
/// pushing every interesting event into the worker's command channel.
pub fn spawn_listener(
    info: ClientInfo,
    generation: u64,
    cancel: Arc<AtomicBool>,
    commands: Sender<ServiceCmd>,
) -> Option<std::thread::JoinHandle<()>> {
    std::thread::Builder::new()
        .name("air-ws".to_owned())
        .spawn(move || {
            let send = |kind: WsEventKind| {
                let _ = commands.send(ServiceCmd::WsEvent(WsEvent { generation, kind }));
            };
            loop {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                match connect(&info) {
                    Ok(mut socket) => {
                        log::debug!("LCU WebSocket 已连接 {} (generation {generation})", info.endpoint());
                        send(WsEventKind::Connected);
                        loop {
                            if cancel.load(Ordering::Relaxed) {
                                break;
                            }
                            match socket.read() {
                                Ok(Message::Text(text)) => {
                                    if let Some(kind) = parse_event_message(text.as_str()) {
                                        send(kind);
                                    }
                                }
                                Ok(Message::Close(_)) => break,
                                Ok(_) => {}
                                Err(error) => {
                                    log::debug!("LCU WebSocket 读取结束: {error}");
                                    break;
                                }
                            }
                        }
                        send(WsEventKind::Disconnected);
                    }
                    Err(error) => log::debug!("LCU WebSocket 连接失败: {error}"),
                }
                // Back off ~2 s before reconnecting, but notice cancellation quickly.
                for _ in 0..20 {
                    if cancel.load(Ordering::Relaxed) {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
        })
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_gameflow_phase_event() {
        let frame = r#"[8,"OnJsonApiEvent",{"data":"ChampSelect","eventType":"Update","uri":"/lol-gameflow/v1/gameflow-phase"}]"#;
        assert_eq!(parse_event_message(frame), Some(WsEventKind::GameflowPhase("ChampSelect".into())));
    }

    #[test]
    fn parses_ready_check_and_ignores_unknown() {
        let ready = r#"[8,"OnJsonApiEvent",{"data":{"state":"InProgress"},"eventType":"Update","uri":"/lol-matchmaking/v1/ready-check"}]"#;
        assert_eq!(parse_event_message(ready), Some(WsEventKind::ReadyCheck));
        let other = r#"[8,"OnJsonApiEvent",{"data":{},"eventType":"Update","uri":"/lol-chat/v1/me"}]"#;
        assert_eq!(parse_event_message(other), None);
        assert_eq!(parse_event_message("not json"), None);
        assert_eq!(parse_event_message(r#"[5,"OnJsonApiEvent"]"#), None);
    }

    #[test]
    fn base64_matches_rfc_examples() {
        assert_eq!(basic_auth("x"), "cmlvdDp4");
        assert_eq!(basic_auth(""), "cmlvdDo=");
    }
}
