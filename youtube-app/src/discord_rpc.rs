use std::path::PathBuf;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use discord_rich_presence::{
    activity::{Activity, ActivityType, Assets, Button, StatusDisplayType, Timestamps},
    DiscordIpc, DiscordIpcClient,
};
use serde::Deserialize;

/// Fallback Discord Application (Client) ID (public identifier, not a secret).
/// Can be overridden via `DISCORD_CLIENT_ID` env var or
/// `%LOCALAPPDATA%\rustube\discord_client_id.txt` (with fallback to `youtube-app`).
const DEFAULT_DISCORD_CLIENT_ID: &str = "1583125846170931285";
const GITHUB_REPO_URL: &str = "https://github.com/bucdtm/Rustube";
const YOUTUBE_ICON_URL: &str =
    "https://raw.githubusercontent.com/bucdtm/Rustube/main/youtube-app/assets/youtube.png";
const PLAY_ICON_URL: &str =
    "https://raw.githubusercontent.com/bucdtm/Rustube/main/youtube-app/assets/play.png";
const PAUSE_ICON_URL: &str =
    "https://raw.githubusercontent.com/bucdtm/Rustube/main/youtube-app/assets/pause.png";

fn default_playback_rate() -> f64 {
    1.0
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct PlaybackState {
    pub url: String,
    pub title: String,
    pub channel: String,
    pub paused: bool,
    pub current_time: f64,
    pub duration: f64,
    #[serde(default = "default_playback_rate")]
    pub playback_rate: f64,
    #[serde(default = "default_true")]
    pub can_prev: bool,
    #[serde(default = "default_true")]
    pub can_next: bool,
    #[serde(default)]
    pub is_short: bool,
    #[serde(default)]
    pub video_id: Option<String>,
    #[serde(default)]
    pub sent_at_ms: i64,
}

enum RpcCommand {
    Update(PlaybackState),
    Shutdown,
}

pub struct DiscordRpcHandle {
    tx: Sender<RpcCommand>,
    join: Option<JoinHandle<()>>,
}

impl DiscordRpcHandle {
    pub fn start() -> Self {
        let (tx, rx) = mpsc::channel::<RpcCommand>();
        let join = thread::spawn(move || {
            let Some(client_id) = load_client_id() else {
                // Drain channel until shutdown if no Client ID is configured.
                while let Ok(cmd) = rx.recv() {
                    if matches!(cmd, RpcCommand::Shutdown) {
                        break;
                    }
                }
                return;
            };

            let mut client = DiscordIpcClient::new(&client_id);
            let mut connected = false;
            let mut latest_state: Option<PlaybackState> = None;
            let browse_start_ms = now_unix_ms();

            loop {
                let mut should_send = false;
                match rx.recv_timeout(Duration::from_secs(8)) {
                    Ok(RpcCommand::Update(state)) => {
                        latest_state = Some(state);
                        should_send = true;
                        // Coalesce bursty updates.
                        while let Ok(cmd) = rx.try_recv() {
                            match cmd {
                                RpcCommand::Update(s) => latest_state = Some(s),
                                RpcCommand::Shutdown => {
                                    if connected {
                                        let _ = client.close();
                                    }
                                    return;
                                }
                            }
                        }
                    }
                    Ok(RpcCommand::Shutdown) | Err(RecvTimeoutError::Disconnected) => {
                        if connected {
                            let _ = client.close();
                        }
                        return;
                    }
                    Err(RecvTimeoutError::Timeout) => {
                        if !connected && latest_state.is_some() {
                            should_send = true;
                        }
                    }
                }

                if should_send {
                    if let Some(ref state) = latest_state {
                        if !connected {
                            if client.connect().is_ok() {
                                connected = true;
                            }
                        }
                        if connected {
                            if send_state(&mut client, state, browse_start_ms).is_err() {
                                connected = false;
                                let _ = client.close();
                            }
                        }
                    }
                }
            }
        });

        Self {
            tx,
            join: Some(join),
        }
    }

    pub fn update(&self, state: PlaybackState) {
        let _ = self.tx.send(RpcCommand::Update(state));
    }

    pub fn shutdown(&mut self) {
        let _ = self.tx.send(RpcCommand::Shutdown);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

impl Drop for DiscordRpcHandle {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn load_client_id() -> Option<String> {
    if let Ok(val) = std::env::var("DISCORD_CLIENT_ID") {
        let trimmed = val.trim().to_string();
        if !trimmed.is_empty() {
            return Some(trimmed);
        }
    }

    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    for folder in ["rustube", "youtube-app"] {
        let cfg_path = base.join(folder).join("discord_client_id.txt");
        if let Ok(contents) = std::fs::read_to_string(cfg_path) {
            let trimmed = contents.trim().to_string();
            if !trimmed.is_empty() {
                return Some(trimmed);
            }
        }
    }

    let default = DEFAULT_DISCORD_CLIENT_ID.trim();
    if !default.is_empty() {
        Some(default.to_string())
    } else {
        None
    }
}

fn now_unix_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn extract_video_id(url: &str) -> Option<(String, bool)> {
    let lower = url.to_ascii_lowercase();
    if let Some(pos) = lower.find("youtube.com/shorts/") {
        let rest = &url[pos + "youtube.com/shorts/".len()..];
        let id: String = rest
            .chars()
            .take_while(|&c| c != '?' && c != '&' && c != '#' && c != '/')
            .collect();
        if !id.is_empty() {
            return Some((id, true));
        }
    }

    if lower.contains("youtube.com/watch") {
        if let Some(q_idx) = url.find('?') {
            let query = &url[q_idx + 1..];
            for pair in query.split('&') {
                if let Some(val) = pair.strip_prefix("v=") {
                    let id: String = val.chars().take_while(|&c| c != '#').collect();
                    if !id.is_empty() {
                        return Some((id, false));
                    }
                }
            }
        }
    }

    if let Some(pos) = lower.find("youtu.be/") {
        let rest = &url[pos + "youtu.be/".len()..];
        let id: String = rest
            .chars()
            .take_while(|&c| c != '?' && c != '&' && c != '#' && c != '/')
            .collect();
        if !id.is_empty() {
            return Some((id, false));
        }
    }

    None
}

fn format_discord_text(s: &str, max_chars: usize) -> String {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let count = trimmed.chars().count();
    let mut out = if count > max_chars && max_chars > 3 {
        let mut t: String = trimmed.chars().take(max_chars - 3).collect();
        t.push_str("...");
        t
    } else if count > max_chars {
        trimmed.chars().take(max_chars).collect()
    } else {
        trimmed.to_string()
    };

    // Discord rejects 1-character details/state fields.
    if out.chars().count() == 1 {
        out.push(' ');
    }
    out
}

fn clean_video_title(raw: &str) -> String {
    let trimmed = raw.trim();
    let stripped = trimmed
        .strip_suffix(" - YouTube")
        .unwrap_or(trimmed)
        .trim();
    if stripped.is_empty() {
        "Watching a video".to_string()
    } else {
        stripped.to_string()
    }
}

fn send_state(
    client: &mut DiscordIpcClient,
    state: &PlaybackState,
    browse_start_ms: i64,
) -> Result<(), Box<dyn std::error::Error>> {
    if let Some((video_id, is_short)) = extract_video_id(&state.url) {
        let title = format_discord_text(&clean_video_title(&state.title), 128);
        let channel = state.channel.trim();
        let state_text = if state.paused {
            if channel.is_empty() {
                "Paused".to_string()
            } else {
                format_discord_text(&format!("Paused • {channel}"), 128)
            }
        } else if !channel.is_empty() {
            format_discord_text(channel, 128)
        } else if is_short {
            "Watching Shorts".to_string()
        } else {
            "Watching YouTube".to_string()
        };

        let watch_url = if is_short {
            format!("https://www.youtube.com/shorts/{video_id}")
        } else {
            format!("https://www.youtube.com/watch?v={video_id}")
        };
        let thumb_url = format!("https://i.ytimg.com/vi/{video_id}/hqdefault.jpg");

        let (small_img, small_txt) = if state.paused {
            (PAUSE_ICON_URL, "Paused")
        } else {
            (PLAY_ICON_URL, "Playing")
        };

        let assets = Assets::new()
            .large_image(&thumb_url)
            .large_text(&title)
            .small_image(small_img)
            .small_text(small_txt);

        let buttons = vec![
            Button::new("Watch on YouTube", &watch_url),
            Button::new("Get Rustube on GitHub", GITHUB_REPO_URL),
        ];

        let mut activity = Activity::new()
            .activity_type(ActivityType::Watching)
            .status_display_type(StatusDisplayType::Details)
            .details(&title)
            .details_url(&watch_url)
            .state(&state_text)
            .assets(assets)
            .buttons(buttons);

        if !state.paused {
            let now_ms = now_unix_ms();
            let pos_ms = (state.current_time.max(0.0) * 1000.0) as i64;
            let start_ms = now_ms - pos_ms;
            let mut ts = Timestamps::new().start(start_ms);
            if state.duration.is_finite() && state.duration > 0.0 {
                let dur_ms = (state.duration * 1000.0) as i64;
                ts = ts.end(start_ms + dur_ms);
            }
            activity = activity.timestamps(ts);
        }

        client.set_activity(activity)?;
    } else {
        let lower = state.url.to_ascii_lowercase();
        let (details, sub) = if lower.contains("youtube.com/results") {
            ("Searching YouTube", "Search")
        } else if lower.contains("youtube.com/feed/subscriptions") {
            ("Browsing Subscriptions", "Subscriptions")
        } else if lower.contains("youtube.com/feed/") {
            ("Browsing YouTube", "Feed")
        } else if lower.contains("youtube.com/playlist") {
            ("Browsing a Playlist", "Playlist")
        } else if lower.contains("youtube.com/@") || lower.contains("youtube.com/channel/") {
            ("Viewing a Channel", "Channel")
        } else {
            ("Browsing YouTube", "Home")
        };

        let assets = Assets::new()
            .large_image(YOUTUBE_ICON_URL)
            .large_text("Rustube • YouTube");

        let activity = Activity::new()
            .activity_type(ActivityType::Watching)
            .status_display_type(StatusDisplayType::Name)
            .details(details)
            .state(sub)
            .assets(assets)
            .timestamps(Timestamps::new().start(browse_start_ms))
            .buttons(vec![Button::new("Get Rustube on GitHub", GITHUB_REPO_URL)]);

        client.set_activity(activity)?;
    }

    Ok(())
}
