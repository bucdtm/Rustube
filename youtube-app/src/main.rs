#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::cell::RefCell;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::process::Command;
use std::rc::Rc;
use std::thread;
use std::time::Duration;

mod discord_rpc;
mod notchi_bridge;
#[cfg(windows)]
mod taskbar;

use discord_rpc::{DiscordRpcHandle, PlaybackState};
use notchi_bridge::{NotchiBridgeHandle, NotchiCommand};
#[cfg(windows)]
use tao::platform::windows::{WindowBuilderExtWindows, WindowExtWindows};
use tao::{
    dpi::{LogicalSize, PhysicalPosition, PhysicalSize},
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    window::{Icon, WindowBuilder},
};
use wry::{NewWindowResponse, Rect, WebContext, WebViewBuilder};

const MCP_ADDR: &str = "127.0.0.1:47821";
const MP3_DOWNLOADER_EXE: &str = r"C:\Users\Admin\Tools\mp3-downloader\mp3-downloader.exe";
const TOPBAR_HEIGHT_LOGICAL: f64 = 30.0;

const TOPBAR_HTML: &str = r##"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="UTF-8" />
<style>
  * { box-sizing: border-box; margin: 0; padding: 0; user-select: none; }
  html, body {
    width: 100%;
    height: 100%;
    overflow: hidden;
    background: #0F0F0F;
    color: #E4E4E7;
    font-family: "Segoe UI", system-ui, -apple-system, sans-serif;
  }
  .bar {
    width: 100%;
    height: 100%;
    display: flex;
    align-items: center;
    padding: 0 0 0 10px;
    border-bottom: 1px solid rgba(255, 255, 255, 0.06);
    gap: 6px;
  }
  .brand {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 11.5px;
    font-weight: 600;
    letter-spacing: -0.01em;
    color: #D4D4D8;
    flex-shrink: 0;
    padding-right: 4px;
  }
  .brand svg {
    display: block;
    flex-shrink: 0;
  }
  .nav {
    display: flex;
    align-items: center;
    gap: 1px;
    flex-shrink: 0;
  }
  .icon-btn {
    border: none;
    outline: none;
    background: transparent;
    color: #8E8E98;
    width: 24px;
    height: 22px;
    border-radius: 5px;
    cursor: pointer;
    display: flex;
    align-items: center;
    justify-content: center;
    transition: background 0.12s ease, color 0.12s ease, transform 0.08s ease;
  }
  .icon-btn:hover {
    background: rgba(255, 255, 255, 0.08);
    color: #FFFFFF;
  }
  .icon-btn:active {
    transform: scale(0.92);
  }
  .drag-zone {
    flex: 1;
    height: 100%;
    min-width: 24px;
  }
  .status {
    font-size: 11px;
    color: #8E8E98;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    max-width: 0;
    opacity: 0;
    padding: 0;
    transition: opacity 0.18s ease, max-width 0.22s ease, padding 0.18s ease;
    flex-shrink: 1;
  }
  .status.visible {
    max-width: 220px;
    opacity: 1;
    padding: 0 4px;
  }
  .status.ok { color: #4ADE80; }
  .status.err { color: #F87171; }
  .status.busy { color: #FF7862; }
  .actions {
    display: flex;
    align-items: center;
    gap: 2px;
    flex-shrink: 0;
    padding-right: 4px;
  }
  .act-btn {
    border: none;
    outline: none;
    background: transparent;
    color: #B4B4BC;
    height: 22px;
    padding: 0 7px;
    border-radius: 5px;
    font-size: 10.5px;
    font-weight: 600;
    letter-spacing: 0.02em;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    transition: background 0.12s ease, color 0.12s ease, opacity 0.15s ease, transform 0.08s ease;
  }
  .act-btn:active:not(:disabled) {
    transform: scale(0.94);
  }
  .act-btn:disabled {
    opacity: 0.26;
    cursor: default;
  }
  .act-btn.mp3:hover:not(:disabled) {
    background: rgba(255, 78, 56, 0.16);
    color: #FF7862;
  }
  .act-btn.mp4:hover:not(:disabled) {
    background: rgba(255, 255, 255, 0.09);
    color: #FFFFFF;
  }
  .win-controls {
    display: flex;
    align-items: stretch;
    height: 100%;
    flex-shrink: 0;
  }
  .win-btn {
    border: none;
    outline: none;
    background: transparent;
    color: #A1A1AA;
    width: 38px;
    height: 100%;
    cursor: pointer;
    display: flex;
    align-items: center;
    justify-content: center;
    transition: background 0.12s ease, color 0.12s ease;
  }
  .win-btn:hover {
    background: rgba(255, 255, 255, 0.08);
    color: #FFFFFF;
  }
  .win-btn.close:hover {
    background: #C42B1C;
    color: #FFFFFF;
  }
</style>
</head>
<body>
  <div class="bar" id="bar">
    <div class="brand">
      <svg width="16" height="14" viewBox="0 0 24 21" fill="none" aria-hidden="true">
        <defs>
          <linearGradient id="rtGrad" x1="0" y1="0" x2="24" y2="21" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stop-color="#FF3B28"/>
            <stop offset="52%" stop-color="#E61D24"/>
            <stop offset="100%" stop-color="#B81F18"/>
          </linearGradient>
        </defs>
        <rect x="0.5" y="0.5" width="23" height="20" rx="5.5" fill="url(#rtGrad)"/>
        <path d="M9.7 6.3C9.7 5.75 10.3 5.42 10.76 5.71L16.35 9.41C16.76 9.68 16.76 10.28 16.35 10.55L10.76 14.25C10.3 14.54 9.7 14.21 9.7 13.66V6.3Z" fill="#FFFFFF"/>
      </svg>
      <span>Rustube</span>
    </div>

    <div class="nav">
      <button class="icon-btn" id="btnBack" title="Back" aria-label="Back">
        <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round">
          <polyline points="15 18 9 12 15 6"/>
        </svg>
      </button>
      <button class="icon-btn" id="btnFwd" title="Forward" aria-label="Forward">
        <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round">
          <polyline points="9 18 15 12 9 6"/>
        </svg>
      </button>
      <button class="icon-btn" id="btnReload" title="Reload" aria-label="Reload">
        <svg width="12.5" height="12.5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round">
          <path d="M21 12a9 9 0 1 1-2.64-6.36"/>
          <polyline points="21 3 21 9 15 9"/>
        </svg>
      </button>
      <button class="icon-btn" id="btnHome" title="Home" aria-label="Home">
        <svg width="12.5" height="12.5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
          <path d="M3 10.5L12 3l9 7.5"/>
          <path d="M5.5 9.5V20a1 1 0 0 0 1 1h11a1 1 0 0 0 1-1V9.5"/>
        </svg>
      </button>
    </div>

    <div class="drag-zone" id="dragZone"></div>

    <div class="status" id="statusText"></div>

    <div class="actions">
      <button class="act-btn mp3" id="btnMp3" disabled title="Open a video or Short to download MP3">
        <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round">
          <path d="M9 18V5l12-2v13"/>
          <circle cx="6" cy="18" r="3"/>
          <circle cx="18" cy="16" r="3"/>
        </svg>
        <span>MP3</span>
      </button>
      <button class="act-btn mp4" id="btnMp4" disabled title="Open a video or Short to download MP4">
        <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round">
          <path d="M12 3v12"/>
          <polyline points="7 10 12 15 17 10"/>
          <path d="M5 20h14"/>
        </svg>
        <span>MP4</span>
      </button>
    </div>

    <div class="win-controls">
      <button class="win-btn" id="btnMin" title="Minimize" aria-label="Minimize">
        <svg width="10" height="10" viewBox="0 0 10 10" fill="none" stroke="currentColor" stroke-width="1.15">
          <line x1="0.5" y1="5" x2="9.5" y2="5"/>
        </svg>
      </button>
      <button class="win-btn" id="btnMax" title="Maximize" aria-label="Maximize">
        <svg id="iconMax" width="10" height="10" viewBox="0 0 10 10" fill="none" stroke="currentColor" stroke-width="1.1">
          <rect x="1" y="1" width="8" height="8" rx="0.8"/>
        </svg>
        <svg id="iconRestore" style="display:none" width="10" height="10" viewBox="0 0 10 10" fill="none" stroke="currentColor" stroke-width="1.1">
          <path d="M2.8 2.8V1.2H8.8V7.2H7.2"/>
          <rect x="1.2" y="2.8" width="6" height="6" rx="0.6"/>
        </svg>
      </button>
      <button class="win-btn close" id="btnClose" title="Close" aria-label="Close">
        <svg width="10" height="10" viewBox="0 0 10 10" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round">
          <line x1="1.2" y1="1.2" x2="8.8" y2="8.8"/>
          <line x1="8.8" y1="1.2" x2="1.2" y2="8.8"/>
        </svg>
      </button>
    </div>
  </div>

<script>
  function post(msg) {
    if (window.ipc && typeof window.ipc.postMessage === 'function') {
      window.ipc.postMessage(msg);
    }
  }

  document.addEventListener('contextmenu', (e) => e.preventDefault());

  let statusTimer = null;

  function showStatus(text, kind, autoHideMs) {
    const st = document.getElementById('statusText');
    if (statusTimer) {
      clearTimeout(statusTimer);
      statusTimer = null;
    }
    st.textContent = text;
    st.className = 'status visible' + (kind ? (' ' + kind) : '');
    if (autoHideMs > 0) {
      statusTimer = setTimeout(() => {
        statusTimer = null;
        st.className = 'status';
      }, autoHideMs);
    }
  }

  window.__setVideoReady = function (ready) {
    const mp3 = document.getElementById('btnMp3');
    const mp4 = document.getElementById('btnMp4');
    mp3.disabled = !ready;
    mp4.disabled = !ready;
    mp3.title = ready ? 'Download MP3 via MCP' : 'Open a video or Short to download MP3';
    mp4.title = ready ? 'Download MP4 via MCP' : 'Open a video or Short to download MP4';
  };

  window.__setMcpFeedback = function (ok, msg) {
    showStatus((ok ? '\u2713 ' : '\u2717 ') + msg, ok ? 'ok' : 'err', 2600);
  };

  window.__setMaximized = function (isMax) {
    document.getElementById('iconMax').style.display = isMax ? 'none' : 'block';
    document.getElementById('iconRestore').style.display = isMax ? 'block' : 'none';
    const btn = document.getElementById('btnMax');
    btn.title = isMax ? 'Restore' : 'Maximize';
  };

  document.getElementById('btnBack').addEventListener('click', () => post('nav:back'));
  document.getElementById('btnFwd').addEventListener('click', () => post('nav:forward'));
  document.getElementById('btnReload').addEventListener('click', () => post('nav:reload'));
  document.getElementById('btnHome').addEventListener('click', () => post('nav:home'));

  document.getElementById('btnMp3').addEventListener('click', () => {
    showStatus('Sending MP3\u2026', 'busy', 0);
    post('mcp:mp3');
  });
  document.getElementById('btnMp4').addEventListener('click', () => {
    showStatus('Sending MP4\u2026', 'busy', 0);
    post('mcp:mp4');
  });

  const bar = document.getElementById('bar');
  bar.addEventListener('mousedown', (e) => {
    if (e.button === 0 && !e.target.closest('button')) {
      post('win:drag');
    }
  });
  bar.addEventListener('dblclick', (e) => {
    if (!e.target.closest('button')) {
      post('win:maximize');
    }
  });

  document.getElementById('btnMin').addEventListener('click', () => post('win:minimize'));
  document.getElementById('btnMax').addEventListener('click', () => post('win:maximize'));
  document.getElementById('btnClose').addEventListener('click', () => post('win:close'));
</script>
</body>
</html>
"##;

const YT_URL_SYNC_JS: &str = r#"
(function () {
    if (window.__ytUrlSyncInstalled) return;
    window.__ytUrlSyncInstalled = true;
    let lastUrl = '';
    let lastRpcKey = '';
    let lastTime = 0;
    let lastWall = Date.now();
    let hookedVideo = null;
    let isBuffering = false;

    function postMsg(msg) {
        if (window.ipc && typeof window.ipc.postMessage === 'function') {
            window.ipc.postMessage(msg);
        }
    }

    function getVideoTitle(isShort) {
        if (isShort) {
            const shortTitle = document.querySelector('ytd-reel-video-renderer[is-active] h2.ytd-reel-player-header-renderer');
            if (shortTitle && shortTitle.textContent.trim()) return shortTitle.textContent.trim();
        }
        const h1 = document.querySelector('h1.ytd-watch-metadata yt-formatted-string, ytd-watch-metadata h1');
        if (h1 && h1.textContent.trim()) return h1.textContent.trim();
        return document.title.replace(/\s*-\s*YouTube$/, '').trim();
    }

    function getChannelName(isShort) {
        if (isShort) {
            const shortCh = document.querySelector('ytd-reel-video-renderer[is-active] ytd-channel-name a');
            if (shortCh && shortCh.textContent.trim()) return shortCh.textContent.trim();
        }
        const ch = document.querySelector('ytd-watch-metadata ytd-channel-name a, #owner #channel-name a');
        if (ch && ch.textContent.trim()) return ch.textContent.trim();
        return '';
    }

    function activeVideo() {
        return document.querySelector('video.html5-main-video') || document.querySelector('video');
    }

    function attachVideoListeners(video) {
        if (!video || video === hookedVideo) return;
        hookedVideo = video;
        isBuffering = false;
        video.addEventListener('waiting', () => { isBuffering = true; report(true); });
        video.addEventListener('playing', () => { isBuffering = false; report(true); });
        video.addEventListener('canplay', () => {
            if (isBuffering) { isBuffering = false; report(true); }
        });
        for (const evt of ['play', 'pause', 'seeked', 'loadedmetadata', 'ratechange']) {
            video.addEventListener(evt, () => {
                if (evt === 'pause' || evt === 'seeked') isBuffering = false;
                report(true);
            });
        }
    }

    function extractVideoId(url) {
        const lower = url.toLowerCase();
        const shortsIdx = lower.indexOf('youtube.com/shorts/');
        if (shortsIdx !== -1) {
            return url.slice(shortsIdx + 'youtube.com/shorts/'.length).split(/[?&#/]/)[0] || null;
        }
        try {
            const u = new URL(url);
            if (u.pathname === '/watch') return u.searchParams.get('v');
        } catch (_) {}
        return null;
    }

    function syncMediaSession(url, title, channel, paused, currentTime, duration, playbackRate) {
        if (!('mediaSession' in navigator)) return;
        try {
            const vid = extractVideoId(url);
            if (vid) {
                navigator.mediaSession.playbackState = paused ? 'paused' : 'playing';
                if (typeof MediaMetadata === 'function') {
                    navigator.mediaSession.metadata = new MediaMetadata({
                        title: title || 'YouTube',
                        artist: channel || 'YouTube',
                        album: 'Rustube',
                        artwork: [
                            { src: `https://i.ytimg.com/vi/${vid}/mqdefault.jpg`, sizes: '320x180', type: 'image/jpeg' },
                            { src: `https://i.ytimg.com/vi/${vid}/maxresdefault.jpg`, sizes: '1280x720', type: 'image/jpeg' }
                        ]
                    });
                }
                if (typeof navigator.mediaSession.setPositionState === 'function' && Number.isFinite(duration) && duration > 0) {
                    const pos = Math.max(0, Math.min(duration, Number.isFinite(currentTime) ? currentTime : 0));
                    const rate = Number.isFinite(playbackRate) && playbackRate > 0 ? playbackRate : 1.0;
                    try {
                        navigator.mediaSession.setPositionState({ duration, playbackRate: rate, position: pos });
                    } catch (_) {}
                }
            } else {
                navigator.mediaSession.playbackState = 'none';
            }

            navigator.mediaSession.setActionHandler('play', () => {
                const v = activeVideo();
                if (v) v.play();
                else document.querySelector('.ytp-play-button')?.click();
            });
            navigator.mediaSession.setActionHandler('pause', () => {
                const v = activeVideo();
                if (v) v.pause();
                else document.querySelector('.ytp-play-button')?.click();
            });
            navigator.mediaSession.setActionHandler('previoustrack', () => {
                const up = document.querySelector('#navigation-button-up button');
                if (up) { up.click(); return; }
                const prev = document.querySelector('.ytp-prev-button');
                if (prev && prev.getAttribute('aria-disabled') !== 'true') { prev.click(); return; }
                history.back();
            });
            navigator.mediaSession.setActionHandler('nexttrack', () => {
                const down = document.querySelector('#navigation-button-down button');
                if (down) { down.click(); return; }
                document.querySelector('.ytp-next-button')?.click();
            });
            navigator.mediaSession.setActionHandler('seekto', (details) => {
                const v = activeVideo();
                if (!v || !details || !Number.isFinite(details.seekTime)) return;
                const dur = Number.isFinite(v.duration) && v.duration > 0 ? v.duration : details.seekTime;
                v.currentTime = Math.max(0, Math.min(dur, details.seekTime));
                report(true);
            });
            navigator.mediaSession.setActionHandler('seekbackward', (details) => {
                const v = activeVideo();
                if (!v) return;
                const step = (details && Number.isFinite(details.seekOffset)) ? details.seekOffset : 10;
                v.currentTime = Math.max(0, (Number.isFinite(v.currentTime) ? v.currentTime : 0) - step);
                report(true);
            });
            navigator.mediaSession.setActionHandler('seekforward', (details) => {
                const v = activeVideo();
                if (!v) return;
                const step = (details && Number.isFinite(details.seekOffset)) ? details.seekOffset : 10;
                const cur = Number.isFinite(v.currentTime) ? v.currentTime : 0;
                const dur = Number.isFinite(v.duration) && v.duration > 0 ? v.duration : (cur + step);
                v.currentTime = Math.min(dur, cur + step);
                report(true);
            });
        } catch (_) {}
    }

    function canPrevControl(isShort) {
        if (isShort) return !!document.querySelector('#navigation-button-up button');
        const prev = document.querySelector('.ytp-prev-button');
        if (prev && prev.getAttribute('aria-disabled') !== 'true') return true;
        return window.history.length > 1;
    }

    function canNextControl(isShort) {
        if (isShort) return !!document.querySelector('#navigation-button-down button');
        return !!document.querySelector('.ytp-next-button');
    }

    function report(forceRpc) {
        const cur = window.location.href;
        if (cur !== lastUrl) {
            lastUrl = cur;
            postMsg('url|' + cur);
            forceRpc = true;
        }

        const isShort = cur.toLowerCase().includes('youtube.com/shorts/');
        const video = activeVideo();
        attachVideoListeners(video);

        const paused = video ? !!video.paused : true;
        const currentTime = video && Number.isFinite(video.currentTime) ? video.currentTime : 0;
        const duration = video && Number.isFinite(video.duration) ? video.duration : 0;
        const rawRate = video && Number.isFinite(video.playbackRate) ? video.playbackRate : 1.0;
        const playbackRate = (!paused && isBuffering) ? 0.0 : rawRate;
        const title = getVideoTitle(isShort);
        const channel = getChannelName(isShort);
        const vid = extractVideoId(cur);
        const canPrev = canPrevControl(isShort);
        const canNext = canNextControl(isShort);

        const now = Date.now();
        const elapsed = (now - lastWall) / 1000;
        const expectedTime = paused ? lastTime : (lastTime + elapsed * playbackRate);
        const seeked = video ? Math.abs(currentTime - expectedTime) > 1.5 : false;

        const key = `${cur}|${title}|${channel}|${paused}|${Math.round(duration)}|${playbackRate.toFixed(2)}|${canPrev}|${canNext}`;
        if (forceRpc || key !== lastRpcKey || seeked) {
            lastRpcKey = key;
            lastTime = currentTime;
            lastWall = now;
            syncMediaSession(cur, title, channel, paused, currentTime, duration, playbackRate);
            postMsg('rpc|' + JSON.stringify({
                url: cur,
                title,
                channel,
                paused,
                current_time: currentTime,
                duration,
                playback_rate: playbackRate,
                can_prev: canPrev,
                can_next: canNext,
                is_short: isShort,
                video_id: vid,
                sent_at_ms: now
            }));
        }
    }

    window.__notchiReport = () => report(true);
    window.addEventListener('DOMContentLoaded', () => report(true));
    window.addEventListener('yt-navigate-finish', () => report(true));
    window.addEventListener('popstate', () => report(true));
    setInterval(() => report(false), 400);
})();
"#;

enum UserEvent {
    TitleChanged(String),
    UrlChanged(String),
    PlaybackChanged(PlaybackState),
    #[cfg(windows)]
    TaskbarCommand(u32),
    NotchiCommand(NotchiCommand),
    TopbarCommand(String),
    McpFeedback(bool, String),
}

fn app_data_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let rustube_dir = base.join("rustube").join("webview");
    let legacy_dir = base.join("youtube-app").join("webview");
    let dir = if rustube_dir.exists() {
        rustube_dir
    } else if legacy_dir.exists() {
        legacy_dir
    } else {
        rustube_dir
    };
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn format_window_title(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("YouTube") {
        "Rustube".to_string()
    } else if let Some(prefix) = trimmed.strip_suffix(" - YouTube") {
        format!("{prefix} - Rustube")
    } else {
        trimmed.to_string()
    }
}

fn sd_rounded_box(px: f32, py: f32, bx: f32, by: f32, r: f32) -> f32 {
    let qx = px.abs() - bx + r;
    let qy = py.abs() - by + r;
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
}

fn sd_triangle(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32, cx: f32, cy: f32) -> f32 {
    let edge = |x0: f32, y0: f32, x1: f32, y1: f32| -> (f32, f32) {
        let ex = x1 - x0;
        let ey = y1 - y0;
        let wx = px - x0;
        let wy = py - y0;
        let t = ((wx * ex + wy * ey) / (ex * ex + ey * ey)).clamp(0.0, 1.0);
        let dx = wx - ex * t;
        let dy = wy - ey * t;
        (dx * dx + dy * dy, ex * wy - ey * wx)
    };
    let (d0, c0) = edge(ax, ay, bx, by);
    let (d1, c1) = edge(bx, by, cx, cy);
    let (d2, c2) = edge(cx, cy, ax, ay);
    let area = (bx - ax) * (cy - ay) - (by - ay) * (cx - ax);
    let s = if area > 0.0 { 1.0 } else { -1.0 };
    let inside = c0 * s >= 0.0 && c1 * s >= 0.0 && c2 * s >= 0.0;
    let dist = d0.min(d1).min(d2).sqrt();
    if inside { -dist } else { dist }
}

/// Generates a crisp 64x64 RGBA Rustube icon matching `rustube.ico`.
fn create_app_icon() -> Option<Icon> {
    const SIZE: usize = 64;
    let mut rgba = vec![0u8; SIZE * SIZE * 4];
    let pixel_size = 2.0 / SIZE as f32;
    let aa = pixel_size * 0.9;
    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;

    for y in 0..SIZE {
        for x in 0..SIZE {
            let nx = ((x as f32 + 0.5) / SIZE as f32) * 2.0 - 1.0;
            let ny = ((y as f32 + 0.5) / SIZE as f32) * 2.0 - 1.0;

            let d_box = sd_rounded_box(nx, ny, 0.88, 0.76, 0.30);
            if d_box > aa {
                continue;
            }
            let box_alpha = ((aa - d_box) / (2.0 * aa)).clamp(0.0, 1.0);

            let grad_t = ((nx * 0.45 + ny * 0.55 + 0.85) / 1.7).clamp(0.0, 1.0);
            let (mut r, mut g, mut b) = if grad_t < 0.5 {
                let u = grad_t * 2.0;
                (lerp(255.0, 232.0, u), lerp(62.0, 28.0, u), lerp(38.0, 34.0, u))
            } else {
                let u = (grad_t - 0.5) * 2.0;
                (lerp(232.0, 182.0, u), lerp(28.0, 26.0, u), lerp(34.0, 22.0, u))
            };

            let top_edge = ((-d_box) / 0.14).clamp(0.0, 1.0);
            if ny < 0.0 {
                let hi = (1.0 - top_edge) * ((-ny) / 0.76).clamp(0.0, 1.0) * 0.18;
                r = lerp(r, 255.0, hi);
                g = lerp(g, 210.0, hi);
                b = lerp(b, 190.0, hi);
            } else {
                let sh = (1.0 - top_edge) * (ny / 0.76).clamp(0.0, 1.0) * 0.22;
                r = lerp(r, 40.0, sh);
                g = lerp(g, 5.0, sh);
                b = lerp(b, 5.0, sh);
            }

            let r_tri = 0.055;
            let d_tri = sd_triangle(nx, ny, -0.21, -0.31, 0.34, 0.0, -0.21, 0.31) - r_tri;
            let d_tri_sh =
                sd_triangle(nx, ny - 0.045, -0.21, -0.31, 0.34, 0.0, -0.21, 0.31) - r_tri;
            if d_tri_sh < 0.14 {
                let sh_a = ((0.14 - d_tri_sh) / 0.18).clamp(0.0, 1.0) * 0.26;
                r *= 1.0 - sh_a;
                g *= 1.0 - sh_a;
                b *= 1.0 - sh_a;
            }

            let tri_alpha = ((aa - d_tri) / (2.0 * aa)).clamp(0.0, 1.0);
            if tri_alpha > 0.0 {
                r = lerp(r, 255.0, tri_alpha);
                g = lerp(g, 255.0, tri_alpha);
                b = lerp(b, 255.0, tri_alpha);
            }

            let idx = (y * SIZE + x) * 4;
            rgba[idx] = r.round().clamp(0.0, 255.0) as u8;
            rgba[idx + 1] = g.round().clamp(0.0, 255.0) as u8;
            rgba[idx + 2] = b.round().clamp(0.0, 255.0) as u8;
            rgba[idx + 3] = (box_alpha * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }

    Icon::from_rgba(rgba, SIZE as u32, SIZE as u32).ok()
}

fn is_internal_or_auth_url(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    lower.starts_with("https://www.youtube.com")
        || lower.starts_with("https://youtube.com")
        || lower.starts_with("https://m.youtube.com")
        || lower.starts_with("https://youtu.be")
        || lower.starts_with("https://accounts.google.com")
        || lower.starts_with("https://consent.youtube.com")
        || lower.starts_with("https://studio.youtube.com")
}

fn is_video_url(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    (lower.contains("youtube.com/watch") && lower.contains("v="))
        || lower.contains("youtube.com/shorts/")
}

fn clean_url(url: &str) -> String {
    let trimmed = url.trim();
    if let Some(idx) = trimmed.to_ascii_lowercase().find("&list") {
        trimmed[..idx].to_string()
    } else {
        trimmed.to_string()
    }
}

fn open_in_default_browser(url: &str) {
    #[cfg(target_os = "windows")]
    {
        let _ = Command::new("cmd").args(["/C", "start", "", url]).spawn();
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = Command::new("xdg-open").arg(url).spawn();
    }
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

fn mcp_post(json_body: &str) -> Result<String, String> {
    let addr: SocketAddr = MCP_ADDR
        .parse()
        .map_err(|e| format!("Invalid MCP address: {e}"))?;
    let mut stream =
        TcpStream::connect_timeout(&addr, Duration::from_secs(2)).map_err(|e| e.to_string())?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));

    let req = format!(
        "POST /mcp HTTP/1.1\r\n\
         Host: {MCP_ADDR}\r\n\
         Content-Type: application/json\r\n\
         Accept: application/json\r\n\
         Content-Length: {}\r\n\
         Connection: close\r\n\
         \r\n\
         {json_body}",
        json_body.len()
    );

    stream
        .write_all(req.as_bytes())
        .map_err(|e| format!("Write failed: {e}"))?;
    let _ = stream.flush();

    let mut response = String::new();
    let _ = stream.read_to_string(&mut response);
    if response.starts_with("HTTP/1.1 200") || response.starts_with("HTTP/1.1 202") {
        Ok(response)
    } else {
        Err(format!(
            "MCP server error: {}",
            response.lines().next().unwrap_or("empty response")
        ))
    }
}

fn ensure_mp3_downloader_running() -> Result<(), String> {
    let addr: SocketAddr = MCP_ADDR.parse().unwrap();
    if TcpStream::connect_timeout(&addr, Duration::from_millis(250)).is_ok() {
        return Ok(());
    }

    let exe = PathBuf::from(MP3_DOWNLOADER_EXE);
    if !exe.is_file() {
        return Err(format!("mp3-downloader.exe not found at {MP3_DOWNLOADER_EXE}"));
    }

    let mut cmd = Command::new(&exe);
    if let Some(parent) = exe.parent() {
        cmd.current_dir(parent);
    }
    cmd.spawn()
        .map_err(|e| format!("Failed to launch mp3-downloader: {e}"))?;

    for _ in 0..35 {
        thread::sleep(Duration::from_millis(150));
        if TcpStream::connect_timeout(&addr, Duration::from_millis(200)).is_ok() {
            return Ok(());
        }
    }

    Err("Timed out waiting for MP3 Downloader MCP server".to_string())
}

fn send_video_via_mcp(format: &str, url: &str) -> Result<String, String> {
    ensure_mp3_downloader_running()?;

    let init_req = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"rustube","version":"0.1.0"}}}"#;
    mcp_post(init_req)?;

    let _ = mcp_post(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);

    let cleaned = clean_url(url);
    let call_req = format!(
        r#"{{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{{"name":"download_media","arguments":{{"url":"{}","format":"{}","auto_start":true}}}}}}"#,
        json_escape(&cleaned),
        json_escape(format)
    );
    mcp_post(&call_req)?;

    Ok(format!("Sent {} via MCP", format.to_uppercase()))
}

fn compute_bounds(window: &tao::window::Window) -> (Rect, Rect) {
    let inner = window.inner_size();
    let bar_h = ((TOPBAR_HEIGHT_LOGICAL * window.scale_factor()).round() as u32).min(inner.height);
    let content_h = inner.height.saturating_sub(bar_h);

    let bar_rect = Rect {
        position: PhysicalPosition::new(0, 0).into(),
        size: PhysicalSize::new(inner.width, bar_h).into(),
    };
    let yt_rect = Rect {
        position: PhysicalPosition::new(0, bar_h as i32).into(),
        size: PhysicalSize::new(inner.width, content_h).into(),
    };
    (bar_rect, yt_rect)
}

fn main() -> wry::Result<()> {
    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let title_proxy = event_loop.create_proxy();
    let url_proxy = event_loop.create_proxy();
    let rpc_proxy = event_loop.create_proxy();
    let bar_proxy = event_loop.create_proxy();
    let mcp_proxy = event_loop.create_proxy();

    let mut window_builder = WindowBuilder::new()
        .with_title("Rustube")
        .with_decorations(false)
        .with_inner_size(LogicalSize::new(1280.0, 820.0));

    if let Some(icon) = create_app_icon() {
        window_builder = window_builder.with_window_icon(Some(icon.clone()));
        #[cfg(windows)]
        {
            window_builder = window_builder.with_taskbar_icon(Some(icon));
        }
    }

    let window = window_builder.build(&event_loop).unwrap();
    #[cfg(windows)]
    let taskbar_controls = {
        let tb_proxy = event_loop.create_proxy();
        taskbar::TaskbarControls::new(window.hwnd(), move |id| {
            let _ = tb_proxy.send_event(UserEvent::TaskbarCommand(id));
        })
    };
    let (bar_rect, yt_rect) = compute_bounds(&window);

    let mut web_context = WebContext::new(Some(app_data_dir()));

    let bar_webview = WebViewBuilder::new_with_web_context(&mut web_context)
        .with_html(TOPBAR_HTML)
        .with_bounds(bar_rect)
        .with_ipc_handler(move |req| {
            let _ = bar_proxy.send_event(UserEvent::TopbarCommand(req.body().to_string()));
        })
        .build_as_child(&window)?;

    let yt_webview = WebViewBuilder::new_with_web_context(&mut web_context)
        .with_url("https://www.youtube.com/")
        .with_autoplay(true)
        .with_bounds(yt_rect)
        .with_initialization_script(YT_URL_SYNC_JS)
        .with_ipc_handler(move |req| {
            let body = req.body();
            if let Some(url) = body.strip_prefix("url|") {
                let _ = url_proxy.send_event(UserEvent::UrlChanged(url.to_string()));
            } else if let Some(json) = body.strip_prefix("rpc|") {
                if let Ok(state) = serde_json::from_str::<PlaybackState>(json) {
                    let _ = rpc_proxy.send_event(UserEvent::PlaybackChanged(state));
                }
            }
        })
        .with_document_title_changed_handler(move |title| {
            let _ = title_proxy.send_event(UserEvent::TitleChanged(title));
        })
        .with_new_window_req_handler(|url: String, _features| {
            if is_internal_or_auth_url(&url) {
                NewWindowResponse::Allow
            } else {
                open_in_default_browser(&url);
                NewWindowResponse::Deny
            }
        })
        .build_as_child(&window)?;

    let current_url = Rc::new(RefCell::new(String::from("https://www.youtube.com/")));
    let mut discord_rpc = DiscordRpcHandle::start();
    #[cfg(windows)]
    let window_hwnd = window.hwnd() as isize;
    #[cfg(not(windows))]
    let window_hwnd = 0isize;
    let notchi_proxy = event_loop.create_proxy();
    let mut notchi_bridge = NotchiBridgeHandle::start(window_hwnd, move |cmd| {
        let _ = notchi_proxy.send_event(UserEvent::NotchiCommand(cmd));
    });
    let initial_state = PlaybackState {
        url: "https://www.youtube.com/".to_string(),
        title: "YouTube".to_string(),
        channel: String::new(),
        paused: true,
        current_time: 0.0,
        duration: 0.0,
        playback_rate: 1.0,
        can_prev: false,
        can_next: false,
        is_short: false,
        video_id: None,
        sent_at_ms: 0,
    };
    discord_rpc.update(initial_state.clone());
    notchi_bridge.update(initial_state);

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;

        match event {
            Event::UserEvent(UserEvent::TitleChanged(title)) => {
                window.set_title(&format_window_title(&title));
            }
            Event::UserEvent(UserEvent::UrlChanged(url)) => {
                let ready = is_video_url(&url);
                #[cfg(windows)]
                if !ready {
                    taskbar_controls.update(false, true);
                }
                *current_url.borrow_mut() = url;
                let js = format!("window.__setVideoReady && window.__setVideoReady({ready});");
                let _ = bar_webview.evaluate_script(&js);
            }
            Event::UserEvent(UserEvent::PlaybackChanged(state)) => {
                #[cfg(windows)]
                taskbar_controls.update(is_video_url(&state.url), state.paused);
                notchi_bridge.update(state.clone());
                discord_rpc.update(state);
            }
            Event::UserEvent(UserEvent::NotchiCommand(cmd)) => match cmd {
                NotchiCommand::Prev => {
                    let _ = yt_webview.evaluate_script(
                        r#"(function(){
                            const up = document.querySelector('#navigation-button-up button');
                            if (up) { up.click(); return; }
                            const prev = document.querySelector('.ytp-prev-button');
                            if (prev && prev.getAttribute('aria-disabled') !== 'true') { prev.click(); return; }
                            history.back();
                        })();"#,
                    );
                }
                NotchiCommand::PlayPause => {
                    let _ = yt_webview.evaluate_script(
                        r#"(function(){
                            const v = document.querySelector('video.html5-main-video') || document.querySelector('video');
                            if (v) { if (v.paused) v.play(); else v.pause(); return; }
                            const btn = document.querySelector('.ytp-play-button');
                            if (btn) btn.click();
                        })();"#,
                    );
                }
                NotchiCommand::Next => {
                    let _ = yt_webview.evaluate_script(
                        r#"(function(){
                            const down = document.querySelector('#navigation-button-down button');
                            if (down) { down.click(); return; }
                            const next = document.querySelector('.ytp-next-button');
                            if (next) next.click();
                        })();"#,
                    );
                }
                NotchiCommand::Seek { position_s } => {
                    if position_s.is_finite() {
                        let target = position_s.max(0.0);
                        let js = format!(
                            r#"(function(){{
                                const v = document.querySelector('video.html5-main-video') || document.querySelector('video');
                                if (!v) return;
                                const dur = Number.isFinite(v.duration) && v.duration > 0 ? v.duration : {target:.3};
                                v.currentTime = Math.max(0, Math.min(dur, {target:.3}));
                                if (window.__notchiReport) window.__notchiReport();
                            }})();"#,
                        );
                        let _ = yt_webview.evaluate_script(&js);
                    }
                }
                NotchiCommand::Focus => {
                    window.set_minimized(false);
                    window.set_focus();
                }
            },
            #[cfg(windows)]
            Event::UserEvent(UserEvent::TaskbarCommand(id)) => match id {
                taskbar::BTN_PREV => {
                    let _ = yt_webview.evaluate_script(
                        r#"(function(){
                            const up = document.querySelector('#navigation-button-up button');
                            if (up) { up.click(); return; }
                            const prev = document.querySelector('.ytp-prev-button');
                            if (prev && prev.getAttribute('aria-disabled') !== 'true') { prev.click(); return; }
                            history.back();
                        })();"#,
                    );
                }
                taskbar::BTN_PLAY_PAUSE => {
                    let _ = yt_webview.evaluate_script(
                        r#"(function(){
                            const v = document.querySelector('video.html5-main-video') || document.querySelector('video');
                            if (v) { if (v.paused) v.play(); else v.pause(); return; }
                            const btn = document.querySelector('.ytp-play-button');
                            if (btn) btn.click();
                        })();"#,
                    );
                }
                taskbar::BTN_NEXT => {
                    let _ = yt_webview.evaluate_script(
                        r#"(function(){
                            const down = document.querySelector('#navigation-button-down button');
                            if (down) { down.click(); return; }
                            const next = document.querySelector('.ytp-next-button');
                            if (next) next.click();
                        })();"#,
                    );
                }
                _ => {}
            }
            Event::UserEvent(UserEvent::TopbarCommand(cmd)) => match cmd.as_str() {
                "win:drag" => {
                    let _ = window.drag_window();
                }
                "win:minimize" => {
                    window.set_minimized(true);
                }
                "win:maximize" => {
                    let next = !window.is_maximized();
                    window.set_maximized(next);
                    let _ = bar_webview.evaluate_script(&format!(
                        "window.__setMaximized && window.__setMaximized({next});"
                    ));
                }
                "win:close" => {
                    notchi_bridge.shutdown();
                    discord_rpc.shutdown();
                    *control_flow = ControlFlow::Exit;
                }
                "nav:back" => {
                    let _ = yt_webview.evaluate_script("history.back();");
                }
                "nav:forward" => {
                    let _ = yt_webview.evaluate_script("history.forward();");
                }
                "nav:reload" => {
                    let _ = yt_webview.evaluate_script("location.reload();");
                }
                "nav:home" => {
                    let _ = yt_webview
                        .evaluate_script("window.location.href = 'https://www.youtube.com/';");
                }
                "mcp:mp3" | "mcp:mp4" => {
                    let fmt = if cmd == "mcp:mp4" { "mp4" } else { "mp3" };
                    let url_to_send = current_url.borrow().clone();
                    if is_video_url(&url_to_send) {
                        let proxy = mcp_proxy.clone();
                        thread::spawn(move || match send_video_via_mcp(fmt, &url_to_send) {
                            Ok(msg) => {
                                let _ = proxy.send_event(UserEvent::McpFeedback(true, msg));
                            }
                            Err(err) => {
                                let _ = proxy.send_event(UserEvent::McpFeedback(false, err));
                            }
                        });
                    }
                }
                _ => {}
            },
            Event::UserEvent(UserEvent::McpFeedback(ok, msg)) => {
                let js = format!(
                    "window.__setMcpFeedback && window.__setMcpFeedback({}, \"{}\");",
                    if ok { "true" } else { "false" },
                    json_escape(&msg)
                );
                let _ = bar_webview.evaluate_script(&js);
            }
            Event::WindowEvent {
                event: WindowEvent::Resized(_),
                ..
            } => {
                let (b_rect, y_rect) = compute_bounds(&window);
                let _ = bar_webview.set_bounds(b_rect);
                let _ = yt_webview.set_bounds(y_rect);
                let is_max = window.is_maximized();
                let _ = bar_webview.evaluate_script(&format!(
                    "window.__setMaximized && window.__setMaximized({is_max});"
                ));
            }
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                notchi_bridge.shutdown();
                discord_rpc.shutdown();
                *control_flow = ControlFlow::Exit;
            }
            _ => {}
        }
    });
}
