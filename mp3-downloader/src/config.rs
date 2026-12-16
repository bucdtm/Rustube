use chrono::Local;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub const YTDLP_GITHUB_URL: &str = "https://github.com/yt-dlp/yt-dlp";
pub const YTDLP_RELEASE_EXE_URL: &str =
    "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe";

pub const NAMING_TEMPLATES: &[(u8, &str, &str)] = &[
    (1, "Title only (e.g., Song.mp3)", "%(title)s.%(ext)s"),
    (
        2,
        "Artist / Channel - Title (e.g., Artist - Song.mp3)",
        "%(uploader)s - %(title)s.%(ext)s",
    ),
    (
        3,
        "Title + ID (e.g., Song [dQw4w9WgXcQ].mp3)",
        "%(title)s [%(id)s].%(ext)s",
    ),
    (4, "Custom template", ""),
];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub download_dir: String,
    pub organize_by_date: bool,
    pub default_format: String,
    pub naming_choice: u8,
    pub naming_template: String,
    pub audio_quality: String,
    pub embed_metadata: bool,
    pub embed_thumbnail: bool,
    pub ytdlp_path: String,
}

impl Default for AppConfig {
    fn default() -> Self {
        let desktop = dirs::desktop_dir().unwrap_or_else(|| PathBuf::from("."));
        let default_dl = desktop.join("MP3_Downloads");
        Self {
            download_dir: default_dl.to_string_lossy().to_string(),
            organize_by_date: false,
            default_format: "mp3".to_string(),
            naming_choice: 1,
            naming_template: "%(title)s.%(ext)s".to_string(),
            audio_quality: "0".to_string(),
            embed_metadata: true,
            embed_thumbnail: true,
            ytdlp_path: "yt-dlp".to_string(),
        }
    }
}

/// Returns the base directory where `config.json` and local `yt-dlp.exe` live.
/// Prefers the directory of the running executable, falling back to current working dir.
pub fn get_base_dir() -> PathBuf {
    if let Ok(exe_path) = std::env::current_exe() {
        if let Some(parent) = exe_path.parent() {
            // If running from target/release or target/debug during cargo run,
            // check if Cargo.toml is two levels up so config.json stays in project root if desired,
            // otherwise use the exe's directory.
            let is_target_dir = parent
                .file_name()
                .map(|n| n == "debug" || n == "release")
                .unwrap_or(false)
                && parent
                    .parent()
                    .and_then(|p| p.file_name())
                    .map(|n| n == "target")
                    .unwrap_or(false);

            if is_target_dir {
                if let Some(project_root) = parent.parent().and_then(|p| p.parent()) {
                    return project_root.to_path_buf();
                }
            }
            return parent.to_path_buf();
        }
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

pub fn get_config_path() -> PathBuf {
    get_base_dir().join("config.json")
}

pub fn load_config() -> AppConfig {
    let path = get_config_path();
    if let Ok(contents) = fs::read_to_string(&path) {
        if let Ok(cfg) = serde_json::from_str::<AppConfig>(&contents) {
            return cfg;
        }
    }
    AppConfig::default()
}

pub fn save_config(cfg: &AppConfig) -> Result<(), String> {
    let path = get_config_path();
    let json = serde_json::to_string_pretty(cfg).map_err(|e| format!("Serialize error: {e}"))?;
    fs::write(&path, json).map_err(|e| format!("Failed to write {}: {e}", path.display()))
}

/// Finds `yt-dlp` executable:
/// 1. Local `yt-dlp.exe` in base_dir
/// 2. Configured `ytdlp_path` (file or on PATH)
/// 3. System PATH (`yt-dlp` / `yt-dlp.exe`)
pub fn find_yt_dlp(cfg: &AppConfig) -> Option<PathBuf> {
    let local_exe = get_base_dir().join("yt-dlp.exe");
    if local_exe.is_file() {
        return Some(local_exe);
    }

    if !cfg.ytdlp_path.trim().is_empty() {
        let p = PathBuf::from(&cfg.ytdlp_path);
        if p.is_file() {
            return Some(p);
        }
        if let Ok(found) = which::which(&cfg.ytdlp_path) {
            return Some(found);
        }
    }

    for candidate in ["yt-dlp", "yt-dlp.exe"] {
        if let Ok(found) = which::which(candidate) {
            return Some(found);
        }
    }

    None
}

/// Downloads `yt-dlp.exe` from GitHub releases to `target_path` (or `base_dir/yt-dlp.exe`).
/// Calls `progress_cb(downloaded_bytes, total_bytes, status_message)`.
pub fn download_yt_dlp<F>(target_path: Option<PathBuf>, mut progress_cb: F) -> Result<PathBuf, String>
where
    F: FnMut(u64, u64, &str),
{
    let dest = target_path.unwrap_or_else(|| get_base_dir().join("yt-dlp.exe"));
    let tmp_path = dest.with_extension("exe.tmp");

    progress_cb(0, 0, &format!("Connecting to {YTDLP_RELEASE_EXE_URL}..."));

    let client = reqwest::blocking::Client::builder()
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64)")
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;

    let mut resp = client
        .get(YTDLP_RELEASE_EXE_URL)
        .send()
        .map_err(|e| format!("Request failed: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("HTTP error: {}", resp.status()));
    }

    let total_bytes = resp.content_length().unwrap_or(0);
    let mut out_file =
        fs::File::create(&tmp_path).map_err(|e| format!("Failed to create temp file: {e}"))?;

    let mut downloaded: u64 = 0;
    let mut buffer = [0u8; 64 * 1024];

    loop {
        let n = match resp.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) => {
                let _ = fs::remove_file(&tmp_path);
                return Err(format!("Download read error: {e}"));
            }
        };

        if let Err(e) = out_file.write_all(&buffer[..n]) {
            let _ = fs::remove_file(&tmp_path);
            return Err(format!("File write error: {e}"));
        }

        downloaded += n as u64;
        let msg = if total_bytes > 0 {
            format!(
                "Downloading yt-dlp.exe: {:.1} MB / {:.1} MB",
                downloaded as f64 / (1024.0 * 1024.0),
                total_bytes as f64 / (1024.0 * 1024.0)
            )
        } else {
            format!(
                "Downloading yt-dlp.exe: {:.1} MB",
                downloaded as f64 / (1024.0 * 1024.0)
            )
        };
        progress_cb(downloaded, total_bytes, &msg);
    }

    drop(out_file);

    if dest.exists() {
        let _ = fs::remove_file(&dest);
    }

    fs::rename(&tmp_path, &dest).map_err(|e| {
        let _ = fs::remove_file(&tmp_path);
        format!("Failed to finalize yt-dlp.exe: {e}")
    })?;

    progress_cb(
        downloaded,
        total_bytes,
        &format!("yt-dlp.exe successfully downloaded to: {}", dest.display()),
    );

    Ok(dest)
}

/// Expands `~` and `%ENV_VAR%` in a path string.
pub fn expand_path(raw: &str) -> PathBuf {
    let mut s = raw.trim().to_string();

    if s == "~" || s.starts_with("~/") || s.starts_with("~\\") {
        if let Some(home) = dirs::home_dir() {
            let rest = s[1..].trim_start_matches(['/', '\\']);
            s = if rest.is_empty() {
                home.to_string_lossy().to_string()
            } else {
                home.join(rest).to_string_lossy().to_string()
            };
        }
    }

    // Expand %VAR% on Windows
    let mut expanded = String::with_capacity(s.len());
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '%' {
            if let Some(end) = chars[i + 1..].iter().position(|&c| c == '%') {
                let var_name: String = chars[i + 1..i + 1 + end].iter().collect();
                if let Ok(val) = std::env::var(&var_name) {
                    expanded.push_str(&val);
                    i += end + 2;
                    continue;
                }
            }
        }
        expanded.push(chars[i]);
        i += 1;
    }

    PathBuf::from(expanded)
}

pub fn get_effective_download_dir(cfg: &AppConfig) -> PathBuf {
    let base = if cfg.download_dir.trim().is_empty() {
        dirs::desktop_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("MP3_Downloads")
    } else {
        expand_path(&cfg.download_dir)
    };

    let resolved = if cfg.organize_by_date {
        let today = Local::now().format("%Y-%m-%d").to_string();
        base.join(format!("gofile{today}"))
    } else {
        base
    };

    let _ = fs::create_dir_all(&resolved);
    resolved
}

pub fn open_folder_in_explorer(path: &Path) {
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("explorer").arg(path).spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = std::process::Command::new("xdg-open").arg(path).spawn();
    }
}
