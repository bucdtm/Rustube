use crate::config::{
    expand_path, find_yt_dlp, get_effective_download_dir, load_config, open_folder_in_explorer,
    AppConfig, YTDLP_GITHUB_URL,
};
use regex::Regex;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::thread;

static ACTIVE_DOWNLOADS: AtomicUsize = AtomicUsize::new(0);

pub fn is_download_active() -> bool {
    ACTIVE_DOWNLOADS.load(Ordering::SeqCst) > 0
}

struct ActiveDownloadGuard;
impl ActiveDownloadGuard {
    fn new() -> Self {
        ACTIVE_DOWNLOADS.fetch_add(1, Ordering::SeqCst);
        Self
    }
}
impl Drop for ActiveDownloadGuard {
    fn drop(&mut self) {
        ACTIVE_DOWNLOADS.fetch_sub(1, Ordering::SeqCst);
    }
}

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaFormat {
    Mp3,
    Mp4,
}

impl MediaFormat {
    pub fn from_str_lossy(s: &str) -> Self {
        match s.trim().to_lowercase().as_str() {
            "mp4" | "video" => Self::Mp4,
            _ => Self::Mp3,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Mp3 => "mp3",
            Self::Mp4 => "mp4",
        }
    }

    pub fn display_upper(&self) -> &'static str {
        match self {
            Self::Mp3 => "MP3",
            Self::Mp4 => "MP4",
        }
    }
}

pub fn get_target_dir(custom_path: Option<&str>) -> PathBuf {
    if let Some(raw) = custom_path {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            let p = expand_path(trimmed);
            let _ = fs::create_dir_all(&p);
            return p;
        }
    }
    let cfg = load_config();
    get_effective_download_dir(&cfg)
}

pub fn clean_url(url: &str) -> String {
    let trimmed = url.trim();
    if let Some(idx) = trimmed.to_ascii_lowercase().find("&list") {
        trimmed[..idx].to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn extract_urls(text: &str) -> Vec<String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }

    let re = Regex::new(r#"(https?://[^\s<>"]+|www\.[^\s<>"]+)"#).expect("valid regex");
    let matches: Vec<String> = re
        .find_iter(trimmed)
        .map(|m| clean_url(m.as_str()))
        .collect();

    if matches.is_empty() {
        trimmed
            .split_whitespace()
            .filter(|t| t.len() > 3)
            .map(clean_url)
            .collect()
    } else {
        matches
    }
}

pub fn download_media<F>(
    urls: &[String],
    format_override: Option<MediaFormat>,
    mut callback: F,
    open_folder: bool,
    custom_target_dir: Option<&str>,
    cfg_override: Option<&AppConfig>,
) -> Result<PathBuf, String>
where
    F: FnMut(&str),
{
    if urls.is_empty() {
        callback("No valid URLs provided.");
        return Err("No valid URLs provided.".to_string());
    }

    let _active_guard = ActiveDownloadGuard::new();

    let loaded_cfg;
    let cfg = match cfg_override {
        Some(c) => c,
        None => {
            loaded_cfg = load_config();
            &loaded_cfg
        }
    };

    let ytdlp_bin = find_yt_dlp(cfg).ok_or_else(|| {
        let msg = format!(
            "ERROR: yt-dlp was not found on your system!\nPlease run 'setup.bat' or visit: {YTDLP_GITHUB_URL}"
        );
        callback(&msg);
        msg
    })?;

    let dest_dir = match custom_target_dir {
        Some(p) if !p.trim().is_empty() => get_target_dir(Some(p)),
        _ => get_effective_download_dir(cfg),
    };

    let naming_tpl = if cfg.naming_template.trim().is_empty() {
        "%(title)s.%(ext)s"
    } else {
        cfg.naming_template.trim()
    };

    let out_template = dest_dir.join(naming_tpl);
    let mode = format_override.unwrap_or_else(|| MediaFormat::from_str_lossy(&cfg.default_format));

    let mut args: Vec<String> = Vec::new();
    match mode {
        MediaFormat::Mp4 => {
            args.push("-f".to_string());
            args.push(
                "bestvideo[ext=mp4]+bestaudio[ext=m4a]/bestvideo+bestaudio/best[ext=mp4]/best"
                    .to_string(),
            );
            args.push("--merge-output-format".to_string());
            args.push("mp4".to_string());
        }
        MediaFormat::Mp3 => {
            args.push("-x".to_string());
            args.push("--audio-format".to_string());
            args.push("mp3".to_string());
            args.push("--audio-quality".to_string());
            args.push(if cfg.audio_quality.trim().is_empty() {
                "0".to_string()
            } else {
                cfg.audio_quality.clone()
            });
        }
    }

    if cfg.embed_metadata {
        args.push("--embed-metadata".to_string());
    }
    if cfg.embed_thumbnail {
        args.push("--embed-thumbnail".to_string());
        args.push("--no-warnings".to_string());
    }

    args.push("-o".to_string());
    args.push(out_template.to_string_lossy().to_string());
    args.extend(urls.iter().map(|u| clean_url(u)));

    callback(&format!("Target folder: {}", dest_dir.display()));
    callback(&format!(
        "Format: {} | Engine: {}",
        mode.display_upper(),
        ytdlp_bin.display()
    ));
    callback(&format!("Processing {} URL(s)...", urls.len()));
    callback(&"-".repeat(50));

    let mut cmd = Command::new(&ytdlp_bin);
    cmd.args(&args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let mut child = cmd.spawn().map_err(|e| {
        let msg = format!("EXCEPTION: Failed to launch yt-dlp: {e}");
        callback(&msg);
        msg
    })?;

    let (tx, rx) = mpsc::channel::<String>();

    if let Some(stdout) = child.stdout.take() {
        let tx_out = tx.clone();
        thread::spawn(move || {
            let reader = BufReader::new(stdout);
            for line in reader.lines().map_while(Result::ok) {
                let _ = tx_out.send(line);
            }
        });
    }

    if let Some(stderr) = child.stderr.take() {
        let tx_err = tx.clone();
        thread::spawn(move || {
            let reader = BufReader::new(stderr);
            for line in reader.lines().map_while(Result::ok) {
                let _ = tx_err.send(line);
            }
        });
    }

    drop(tx);

    for line in rx {
        callback(&line);
    }

    let status = child.wait().map_err(|e| {
        let msg = format!("EXCEPTION: Failed waiting for yt-dlp: {e}");
        callback(&msg);
        msg
    })?;

    if status.success() {
        callback(&"-".repeat(50));
        callback("SUCCESS: Download & processing completed!");
        callback(&format!("Saved to: {}", dest_dir.display()));
        if open_folder {
            open_folder_in_explorer(&dest_dir);
        }
        Ok(dest_dir)
    } else {
        let code = status.code().unwrap_or(-1);
        let msg = format!("yt-dlp exited with code {code}");
        callback(&format!("ERROR: {msg}"));
        Err(msg)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trims_ampersand_list() {
        assert_eq!(
            clean_url("https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=RDdQw4w9WgXcQ&start_radio=1"),
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ"
        );
        assert_eq!(
            clean_url("https://www.youtube.com/watch?v=abc123&LIST=PL999"),
            "https://www.youtube.com/watch?v=abc123"
        );
        assert_eq!(
            clean_url("https://www.youtube.com/playlist?list=PL999"),
            "https://www.youtube.com/playlist?list=PL999"
        );
    }
}
