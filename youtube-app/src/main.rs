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
#[cfg(windows)]
mod taskbar;

use discord_rpc::{DiscordRpcHandle, PlaybackState};
#[cfg(windows)]
use tao::platform::windows::WindowExtWindows;
use tao::{
    dpi::{LogicalSize, PhysicalPosition, PhysicalSize},
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    window::{Icon, WindowBuilder},
};
use wry::{NewWindowResponse, Rect, WebContext, WebViewBuilder};

const MCP_ADDR: &str = "127.0.0.1:47821";
const MP3_DOWNLOADER_EXE: &str = r"C:\Users\Admin\Tools\mp3-downloader\mp3-downloader.exe";
const TOPBAR_HEIGHT_LOGICAL: f64 = 38.0;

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
    background: #0F0F14;
    color: #ECEEF4;
    font-family: "Segoe UI", system-ui, -apple-system, sans-serif;
  }
  .bar {
    width: 100%;
    height: 100%;
    display: flex;
    align-items: center;
    padding: 0 6px 0 12px;
    border-bottom: 1px solid #262634;
    gap: 8px;
  }
  .brand {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 12.5px;
    font-weight: 600;
    color: #ECEEF4;
    flex-shrink: 0;
  }
  .sep {
    width: 1px;
    height: 16px;
    background: #262634;
    flex-shrink: 0;
  }
  .nav {
    display: flex;
    align-items: center;
    gap: 2px;
    flex-shrink: 0;
  }
  .icon-btn {
    border: none;
    background: transparent;
    color: #8E92A4;
    width: 26px;
    height: 26px;
    border-radius: 6px;
    font-size: 13px;
    cursor: pointer;
    display: flex;
    align-items: center;
    justify-content: center;
    transition: background 0.12s, color 0.12s;
  }
  .icon-btn:hover {
    background: #22222E;
    color: #ECEEF4;
  }
  .mcp-pill {
    display: flex;
    align-items: center;
    gap: 4px;
    background: #17171F;
    border: 1px solid #262634;
    border-radius: 999px;
    padding: 2px 3px;
    flex-shrink: 0;
  }
  .mcp-btn {
    border: none;
    outline: none;
    border-radius: 999px;
    padding: 4px 10px;
    font-size: 11.5px;
    font-weight: 600;
    cursor: pointer;
    transition: background 0.15s, opacity 0.15s, transform 0.1s;
  }
  .mcp-btn:active:not(:disabled) {
    transform: scale(0.95);
  }
  .mcp-btn:disabled {
    opacity: 0.35;
    cursor: default;
  }
  .btn-mp3 {
    background: #7C9BFF;
    color: #0B0B10;
  }
  .btn-mp3:hover:not(:disabled) {
    background: #95B0FF;
  }
  .btn-mp4 {
    background: #22222E;
    color: #ECEEF4;
  }
  .btn-mp4:hover:not(:disabled) {
    background: #2E2E3E;
  }
  .status {
    font-size: 11.5px;
    color: #8E92A4;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    padding-left: 2px;
  }
  .status.ok { color: #4ADE80; }
  .status.err { color: #F87171; }
  .status.busy { color: #7C9BFF; }
  .drag-zone {
    flex: 1;
    height: 100%;
    min-width: 40px;
  }
  .win-controls {
    display: flex;
    align-items: center;
    gap: 2px;
    flex-shrink: 0;
  }
  .win-btn {
    border: none;
    background: transparent;
    color: #8E92A4;
    width: 34px;
    height: 28px;
    border-radius: 6px;
    font-size: 12px;
    cursor: pointer;
    display: flex;
    align-items: center;
    justify-content: center;
    transition: background 0.12s, color 0.12s;
  }
  .win-btn:hover {
    background: #22222E;
    color: #ECEEF4;
  }
  .win-btn.close:hover {
    background: #E04F5F;
    color: #FFFFFF;
  }
</style>
</head>
<body>
  <div class="bar">
    <div class="brand">
      <svg width="18" height="13" viewBox="0 0 24 17" fill="none">
        <rect width="24" height="17" rx="4.5" fill="#FF0000"/>
        <path d="M10 4.5L16.5 8.5L10 12.5V4.5Z" fill="#FFFFFF"/>
      </svg>
      <span>YouTube</span>
    </div>

    <div class="sep"></div>

    <div class="nav">
      <button class="icon-btn" id="btnBack" title="Back">&#9664;</button>
      <button class="icon-btn" id="btnFwd" title="Forward">&#9654;</button>
      <button class="icon-btn" id="btnReload" title="Reload">&#8635;</button>
    </div>

    <div class="sep"></div>

    <div class="mcp-pill">
      <button class="mcp-btn btn-mp3" id="btnMp3" disabled title="Open a video or Short to send to MP3 Downloader">&#8681; MP3</button>
      <button class="mcp-btn btn-mp4" id="btnMp4" disabled title="Open a video or Short to send to MP3 Downloader">MP4</button>
    </div>

    <div class="status" id="statusText">Browse to a video to download</div>

    <div class="drag-zone" id="dragZone"></div>

    <div class="win-controls">
      <button class="win-btn" id="btnMin" title="Minimize">&#8212;</button>
      <button class="win-btn" id="btnMax" title="Maximize">&#9633;</button>
      <button class="win-btn close" id="btnClose" title="Close">&#10005;</button>
    </div>
  </div>

<script>
  function post(msg) {
    if (window.ipc && typeof window.ipc.postMessage === 'function') {
      window.ipc.postMessage(msg);
    }
  }

  let statusTimer = null;

  window.__setVideoReady = function (ready) {
    const mp3 = document.getElementById('btnMp3');
    const mp4 = document.getElementById('btnMp4');
    mp3.disabled = !ready;
    mp4.disabled = !ready;
    if (!statusTimer) {
      const st = document.getElementById('statusText');
      st.className = 'status';
      st.textContent = ready ? 'Ready to send via MCP' : 'Browse to a video to download';
    }
  };

  window.__setMcpFeedback = function (ok, msg) {
    const st = document.getElementById('statusText');
    st.textContent = ok ? ('\u2713 ' + msg) : ('\u2717 ' + msg);
    st.className = 'status ' + (ok ? 'ok' : 'err');
    if (statusTimer) clearTimeout(statusTimer);
    statusTimer = setTimeout(() => {
      statusTimer = null;
      const ready = !document.getElementById('btnMp3').disabled;
      st.className = 'status';
      st.textContent = ready ? 'Ready to send via MCP' : 'Browse to a video to download';
    }, 3200);
  };

  document.getElementById('btnBack').addEventListener('click', () => post('nav:back'));
  document.getElementById('btnFwd').addEventListener('click', () => post('nav:forward'));
  document.getElementById('btnReload').addEventListener('click', () => post('nav:reload'));

  document.getElementById('btnMp3').addEventListener('click', () => {
    const st = document.getElementById('statusText');
    st.textContent = 'Sending MP3 via MCP...';
    st.className = 'status busy';
    post('mcp:mp3');
  });
  document.getElementById('btnMp4').addEventListener('click', () => {
    const st = document.getElementById('statusText');
    st.textContent = 'Sending MP4 via MCP...';
    st.className = 'status busy';
    post('mcp:mp4');
  });

  const dragZone = document.getElementById('dragZone');
  dragZone.addEventListener('mousedown', (e) => {
    if (e.button === 0) post('win:drag');
  });
  dragZone.addEventListener('dblclick', () => post('win:maximize'));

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

    function attachVideoListeners(video) {
        if (!video || video === hookedVideo) return;
        hookedVideo = video;
        for (const evt of ['play', 'pause', 'seeked', 'loadedmetadata']) {
            video.addEventListener(evt, () => report(true));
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

    function syncMediaSession(url, title, channel, paused) {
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
                            { src: `https://i.ytimg.com/vi/${vid}/hqdefault.jpg`, sizes: '480x360', type: 'image/jpeg' }
                        ]
                    });
                }
            } else {
                navigator.mediaSession.playbackState = 'none';
            }

            navigator.mediaSession.setActionHandler('play', () => {
                const v = document.querySelector('video.html5-main-video') || document.querySelector('video');
                if (v) v.play();
                else document.querySelector('.ytp-play-button')?.click();
            });
            navigator.mediaSession.setActionHandler('pause', () => {
                const v = document.querySelector('video.html5-main-video') || document.querySelector('video');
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
        } catch (_) {}
    }

    function report(forceRpc) {
        const cur = window.location.href;
        if (cur !== lastUrl) {
            lastUrl = cur;
            postMsg('url|' + cur);
            forceRpc = true;
        }

        const isShort = cur.toLowerCase().includes('youtube.com/shorts/');
        const video = document.querySelector('video.html5-main-video') || document.querySelector('video');
        attachVideoListeners(video);

        const paused = video ? !!video.paused : true;
        const currentTime = video && Number.isFinite(video.currentTime) ? video.currentTime : 0;
        const duration = video && Number.isFinite(video.duration) ? video.duration : 0;
        const title = getVideoTitle(isShort);
        const channel = getChannelName(isShort);

        const now = Date.now();
        const elapsed = (now - lastWall) / 1000;
        const expectedTime = paused ? lastTime : (lastTime + elapsed);
        const seeked = video ? Math.abs(currentTime - expectedTime) > 2.5 : false;

        const key = `${cur}|${title}|${channel}|${paused}|${Math.round(duration)}`;
        if (forceRpc || key !== lastRpcKey || seeked) {
            lastRpcKey = key;
            lastTime = currentTime;
            lastWall = now;
            syncMediaSession(cur, title, channel, paused);
            postMsg('rpc|' + JSON.stringify({
                url: cur,
                title,
                channel,
                paused,
                current_time: currentTime,
                duration
            }));
        }
    }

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
    TopbarCommand(String),
    McpFeedback(bool, String),
}

fn app_data_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let dir = base.join("youtube-app").join("webview");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// Generates a crisp 64x64 RGBA YouTube-style play icon without external asset files.
fn create_app_icon() -> Option<Icon> {
    const SIZE: usize = 64;
    let mut rgba = vec![0u8; SIZE * SIZE * 4];

    for y in 0..SIZE {
        for x in 0..SIZE {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;

            let rx = (fx - 32.0).abs() - 17.0;
            let ry = (fy - 32.0).abs() - 11.0;
            let dx = rx.max(0.0);
            let dy = ry.max(0.0);
            let dist = (dx * dx + dy * dy).sqrt() + rx.max(ry).min(0.0) - 11.0;

            let idx = (y * SIZE + x) * 4;
            if dist <= 0.5 {
                let alpha = ((0.5 - dist).clamp(0.0, 1.0) * 255.0) as u8;

                let in_triangle = fx >= 26.0
                    && fx <= 43.0
                    && {
                        let t = (fx - 26.0) / (43.0 - 26.0);
                        let half_h = 10.0 * (1.0 - t);
                        (fy - 32.0).abs() <= half_h
                    };

                if in_triangle {
                    rgba[idx] = 255;
                    rgba[idx + 1] = 255;
                    rgba[idx + 2] = 255;
                } else {
                    rgba[idx] = 255;
                    rgba[idx + 1] = 0;
                    rgba[idx + 2] = 0;
                }
                rgba[idx + 3] = alpha;
            }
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

    let init_req = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"youtube-app","version":"0.1.0"}}}"#;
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
        .with_title("YouTube")
        .with_decorations(false)
        .with_inner_size(LogicalSize::new(1280.0, 820.0));

    if let Some(icon) = create_app_icon() {
        window_builder = window_builder.with_window_icon(Some(icon));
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
    discord_rpc.update(PlaybackState {
        url: "https://www.youtube.com/".to_string(),
        title: "YouTube".to_string(),
        channel: String::new(),
        paused: true,
        current_time: 0.0,
        duration: 0.0,
    });

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;

        match event {
            Event::UserEvent(UserEvent::TitleChanged(title)) => {
                if title.is_empty() {
                    window.set_title("YouTube");
                } else {
                    window.set_title(&title);
                }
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
                discord_rpc.update(state);
            }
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
                    window.set_maximized(!window.is_maximized());
                }
                "win:close" => {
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
            }
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                discord_rpc.shutdown();
                *control_flow = ControlFlow::Exit;
            }
            _ => {}
        }
    });
}
