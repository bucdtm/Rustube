//! Native loopback TCP bridge between Rustube and Notchi.
//!
//! Connects quietly to `127.0.0.1:47822` using newline-delimited JSON so
//! Notchi receives instant playback state, 16:9 video IDs, buffering stalls,
//! and HWND identity, while Rustube executes transport, seek, and focus
//! commands directly without WinRT/GSMTC round-trip lag.

use std::io::{BufRead, BufReader, Write};
use std::net::{Shutdown, SocketAddr, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::discord_rpc::PlaybackState;

const NOTCHI_ADDR: &str = "127.0.0.1:47822";
const PROTOCOL_VERSION: u32 = 1;
const CONNECT_TIMEOUT: Duration = Duration::from_millis(250);
const RECONNECT_INTERVAL: Duration = Duration::from_secs(2);
const WRITE_TIMEOUT: Duration = Duration::from_secs(2);
const MAX_LINE_BYTES: usize = 16 * 1024;

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum NotchiCommand {
    PlayPause,
    Next,
    Prev,
    Seek { position_s: f64 },
    Focus,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum BridgeEvent {
    Hello {
        version: u32,
        app_name: &'static str,
        app_id: &'static str,
        hwnd: i64,
    },
    State {
        video_id: Option<String>,
        url: String,
        title: String,
        channel: String,
        is_short: bool,
        paused: bool,
        position_s: f64,
        duration_s: f64,
        playback_rate: f64,
        can_prev: bool,
        can_next: bool,
        sent_at_ms: i64,
    },
    Bye,
}

enum WorkerMsg {
    Update(PlaybackState),
    PeerClosed(u64),
    Shutdown,
}

pub struct NotchiBridgeHandle {
    tx: Sender<WorkerMsg>,
    stop: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
}

impl NotchiBridgeHandle {
    pub fn start<F>(hwnd: isize, on_cmd: F) -> Self
    where
        F: Fn(NotchiCommand) + Send + Sync + 'static,
    {
        let (tx, rx) = mpsc::channel::<WorkerMsg>();
        let stop = Arc::new(AtomicBool::new(false));
        let worker_tx = tx.clone();
        let worker_stop = Arc::clone(&stop);
        let on_cmd = Arc::new(on_cmd);
        let join = thread::Builder::new()
            .name("rustube-notchi".to_string())
            .spawn(move || worker_loop(hwnd as i64, rx, worker_tx, worker_stop, on_cmd))
            .ok();
        Self { tx, stop, join }
    }

    pub fn update(&self, state: PlaybackState) {
        let _ = self.tx.send(WorkerMsg::Update(state));
    }

    pub fn shutdown(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = self.tx.send(WorkerMsg::Shutdown);
        if let Some(handle) = self.join.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for NotchiBridgeHandle {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn worker_loop<F>(
    hwnd: i64,
    rx: mpsc::Receiver<WorkerMsg>,
    tx: Sender<WorkerMsg>,
    stop: Arc<AtomicBool>,
    on_cmd: Arc<F>,
) where
    F: Fn(NotchiCommand) + Send + Sync + 'static,
{
    let Ok(addr) = NOTCHI_ADDR.parse::<SocketAddr>() else {
        return;
    };

    let mut conn: Option<(u64, TcpStream)> = None;
    let mut next_conn_id = 1u64;
    let mut latest_state: Option<PlaybackState> = None;

    loop {
        if stop.load(Ordering::Relaxed) {
            send_bye_and_close(&mut conn);
            return;
        }

        if conn.is_none() {
            if let Ok(stream) = TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT) {
                let _ = stream.set_nodelay(true);
                let _ = stream.set_write_timeout(Some(WRITE_TIMEOUT));
                if let Ok(reader_stream) = stream.try_clone() {
                    let conn_id = next_conn_id;
                    next_conn_id = next_conn_id.wrapping_add(1);
                    let mut stream = stream;
                    let hello = BridgeEvent::Hello {
                        version: PROTOCOL_VERSION,
                        app_name: "Rustube",
                        app_id: "rustube.exe",
                        hwnd,
                    };
                    if write_event(&mut stream, &hello) {
                        let peer_tx = tx.clone();
                        let peer_stop = Arc::clone(&stop);
                        let peer_cb = Arc::clone(&on_cmd);
                        let _ = thread::Builder::new()
                            .name(format!("rustube-notchi-rx-{conn_id}"))
                            .spawn(move || {
                                reader_loop(conn_id, reader_stream, peer_tx, peer_stop, peer_cb)
                            });
                        if let Some(ref st) = latest_state {
                            let ev = state_to_event(st);
                            if !write_event(&mut stream, &ev) {
                                let _ = stream.shutdown(Shutdown::Both);
                                continue;
                            }
                        }
                        conn = Some((conn_id, stream));
                    }
                }
            }
        }

        let wait_result = if conn.is_some() {
            rx.recv().map_err(|_| RecvTimeoutError::Disconnected)
        } else {
            rx.recv_timeout(RECONNECT_INTERVAL)
        };

        match wait_result {
            Ok(WorkerMsg::Update(state)) => {
                latest_state = Some(state);
                // Coalesce any queued updates so Notchi only gets the newest state.
                while let Ok(msg) = rx.try_recv() {
                    match msg {
                        WorkerMsg::Update(s) => latest_state = Some(s),
                        WorkerMsg::PeerClosed(id) => {
                            if conn.as_ref().is_some_and(|(cur, _)| *cur == id) {
                                conn = None;
                            }
                        }
                        WorkerMsg::Shutdown => {
                            send_bye_and_close(&mut conn);
                            return;
                        }
                    }
                }
                if let (Some((_, stream)), Some(st)) = (conn.as_mut(), latest_state.as_ref()) {
                    let ev = state_to_event(st);
                    if !write_event(stream, &ev) {
                        let _ = stream.shutdown(Shutdown::Both);
                        conn = None;
                    }
                }
            }
            Ok(WorkerMsg::PeerClosed(id)) => {
                if conn.as_ref().is_some_and(|(cur, _)| *cur == id) {
                    conn = None;
                }
            }
            Ok(WorkerMsg::Shutdown) | Err(RecvTimeoutError::Disconnected) => {
                send_bye_and_close(&mut conn);
                return;
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
}

fn send_bye_and_close(conn: &mut Option<(u64, TcpStream)>) {
    if let Some((_, mut stream)) = conn.take() {
        let _ = write_event(&mut stream, &BridgeEvent::Bye);
        let _ = stream.shutdown(Shutdown::Both);
    }
}

fn reader_loop<F>(
    conn_id: u64,
    stream: TcpStream,
    tx: Sender<WorkerMsg>,
    stop: Arc<AtomicBool>,
    on_cmd: Arc<F>,
) where
    F: Fn(NotchiCommand) + Send + Sync + 'static,
{
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    loop {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => break,
            Ok(n) => {
                if n > MAX_LINE_BYTES {
                    continue;
                }
                if let Some(cmd) = parse_command(&line) {
                    on_cmd(cmd);
                }
            }
            Err(_) => break,
        }
    }
    let _ = tx.send(WorkerMsg::PeerClosed(conn_id));
}

fn write_event(stream: &mut TcpStream, ev: &BridgeEvent) -> bool {
    let Ok(mut json) = serde_json::to_string(ev) else {
        return false;
    };
    json.push('\n');
    stream
        .write_all(json.as_bytes())
        .and_then(|_| stream.flush())
        .is_ok()
}

fn parse_command(line: &str) -> Option<NotchiCommand> {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_LINE_BYTES {
        return None;
    }
    serde_json::from_str(trimmed).ok()
}

fn extract_video_id(url: &str) -> Option<String> {
    let lower = url.to_ascii_lowercase();
    if let Some(idx) = lower.find("youtube.com/shorts/") {
        let rest = &url[idx + "youtube.com/shorts/".len()..];
        let id = rest.split(['?', '&', '#', '/']).next().unwrap_or("");
        if !id.is_empty() {
            return Some(id.to_string());
        }
    }
    if lower.contains("youtube.com/watch") {
        if let Some(q_idx) = url.find('?') {
            for pair in url[q_idx + 1..].split('&') {
                if let Some(val) = pair.strip_prefix("v=") {
                    let id = val.split('#').next().unwrap_or("");
                    if !id.is_empty() {
                        return Some(id.to_string());
                    }
                }
            }
        }
    }
    None
}

fn now_unix_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn state_to_event(st: &PlaybackState) -> BridgeEvent {
    let video_id = st
        .video_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| extract_video_id(&st.url));
    let sent_at_ms = if st.sent_at_ms > 0 {
        st.sent_at_ms
    } else {
        now_unix_ms()
    };
    BridgeEvent::State {
        video_id,
        url: st.url.clone(),
        title: st.title.clone(),
        channel: st.channel.clone(),
        is_short: st.is_short || st.url.to_ascii_lowercase().contains("youtube.com/shorts/"),
        paused: st.paused,
        position_s: st.current_time,
        duration_s: st.duration,
        playback_rate: st.playback_rate,
        can_prev: st.can_prev,
        can_next: st.can_next,
        sent_at_ms,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_notchi_commands() {
        assert_eq!(
            parse_command("{\"type\":\"play_pause\"}\n"),
            Some(NotchiCommand::PlayPause)
        );
        assert_eq!(
            parse_command("{\"type\":\"seek\",\"position_s\":42.5}\n"),
            Some(NotchiCommand::Seek { position_s: 42.5 })
        );
        assert_eq!(
            parse_command("{\"type\":\"focus\"}"),
            Some(NotchiCommand::Focus)
        );
        assert_eq!(parse_command("   "), None);
        assert_eq!(parse_command("{bad"), None);
    }

    #[test]
    fn extracts_watch_and_shorts_video_ids() {
        assert_eq!(
            extract_video_id("https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=10s").as_deref(),
            Some("dQw4w9WgXcQ")
        );
        assert_eq!(
            extract_video_id("https://www.youtube.com/shorts/abc123XYZ?feature=share").as_deref(),
            Some("abc123XYZ")
        );
        assert_eq!(extract_video_id("https://www.youtube.com/"), None);
    }

    #[test]
    fn serializes_state_and_hello_compatible_with_notchi() {
        let hello = serde_json::to_string(&BridgeEvent::Hello {
            version: 1,
            app_name: "Rustube",
            app_id: "rustube.exe",
            hwnd: 12345,
        })
        .unwrap();
        assert!(hello.contains("\"type\":\"hello\""));
        assert!(hello.contains("\"hwnd\":12345"));

        let st = PlaybackState {
            url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ".into(),
            title: "Song".into(),
            channel: "Artist".into(),
            paused: false,
            current_time: 12.0,
            duration: 213.0,
            playback_rate: 1.0,
            can_prev: true,
            can_next: true,
            is_short: false,
            video_id: None,
            sent_at_ms: 1_700_000_000_000,
        };
        let ev = state_to_event(&st);
        let json = serde_json::to_string(&ev).unwrap();
        assert!(json.contains("\"type\":\"state\""));
        assert!(json.contains("\"video_id\":\"dQw4w9WgXcQ\""));
        assert!(json.contains("\"position_s\":12.0"));
    }
}
