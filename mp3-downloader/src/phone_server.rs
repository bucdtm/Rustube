use crate::config::{get_effective_download_dir, load_config};
use crate::downloader::is_download_active;
use serde_json::json;
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, ErrorKind, Read, Seek, SeekFrom, Write};
use std::net::{IpAddr, TcpListener, TcpStream, UdpSocket};
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, UNIX_EPOCH};

pub const PHONE_PORT: u16 = 47822;

/// Detects the machine's primary LAN IPv4 address for local Wi-Fi sharing.
pub fn get_local_lan_ip() -> String {
    if let Ok(socket) = UdpSocket::bind("0.0.0.0:0") {
        if socket.connect("8.8.8.8:80").is_ok() {
            if let Ok(addr) = socket.local_addr() {
                if let IpAddr::V4(ip) = addr.ip() {
                    if !ip.is_loopback() {
                        return ip.to_string();
                    }
                }
            }
        }
    }
    "127.0.0.1".to_string()
}

pub fn get_phone_url() -> String {
    format!("http://{}:{PHONE_PORT}", get_local_lan_ip())
}

/// Starts the Wi-Fi Phone Web Receiver on `0.0.0.0:47822`.
/// Returns `true` if the TCP listener bound successfully.
pub fn start_phone_server() -> bool {
    let listener = match TcpListener::bind(("0.0.0.0", PHONE_PORT)) {
        Ok(l) => l,
        Err(_) => return false,
    };

    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            thread::spawn(move || {
                handle_client(stream);
            });
        }
    });

    true
}

fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.as_bytes() {
        match *byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*byte as char);
            }
            _ => {
                out.push_str(&format!("%{:02X}", byte));
            }
        }
    }
    out
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

#[derive(Debug)]
struct MediaFileItem {
    name: String,
    size_bytes: u64,
    modified_secs: u64,
    ext: String,
}

/// Returns true only if the file is not currently held open for writing by yt-dlp / ffmpeg.
fn is_file_ready(path: &PathBuf) -> bool {
    OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .is_ok()
}

fn list_media_files() -> Vec<MediaFileItem> {
    let cfg = load_config();
    let dir = get_effective_download_dir(&cfg);
    let mut items = Vec::new();

    if let Ok(entries) = fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|s| s.to_ascii_lowercase())
                .unwrap_or_default();

            if !matches!(ext.as_str(), "mp3" | "mp4" | "m4a" | "wav" | "flac" | "opus") {
                continue;
            }

            if !is_file_ready(&path) {
                continue;
            }

            let name = match path.file_name().and_then(|n| n.to_str()) {
                Some(n) => n.to_string(),
                None => continue,
            };

            let meta = match entry.metadata() {
                Ok(m) => m,
                Err(_) => continue,
            };

            if meta.len() == 0 {
                continue;
            }

            let modified_secs = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);

            items.push(MediaFileItem {
                name,
                size_bytes: meta.len(),
                modified_secs,
                ext,
            });
        }
    }

    items.sort_by(|a, b| b.modified_secs.cmp(&a.modified_secs));
    items
}

fn parse_range_header(header_val: &str, total_size: u64) -> Option<(u64, u64)> {
    if total_size == 0 {
        return None;
    }
    let spec = header_val.trim().strip_prefix("bytes=")?;
    let (start_str, end_str) = spec.split_once('-')?;

    if start_str.is_empty() {
        let suffix: u64 = end_str.trim().parse().ok()?;
        if suffix == 0 {
            return None;
        }
        let start = total_size.saturating_sub(suffix);
        return Some((start, total_size - 1));
    }

    let start: u64 = start_str.trim().parse().ok()?;
    if start >= total_size {
        return None;
    }

    let end = if end_str.trim().is_empty() {
        total_size - 1
    } else {
        end_str.trim().parse::<u64>().ok()?.min(total_size - 1)
    };

    if start <= end {
        Some((start, end))
    } else {
        None
    }
}

fn handle_client(mut stream: TcpStream) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(60)));
    let mut reader = BufReader::new(&stream);

    let mut request_line = String::new();
    if reader.read_line(&mut request_line).unwrap_or(0) == 0 {
        return;
    }
    let parts: Vec<&str> = request_line.split_whitespace().collect();
    if parts.len() < 2 {
        return;
    }
    let method = parts[0];
    let raw_path = parts[1].split('?').next().unwrap_or("/");

    let mut range_header: Option<String> = None;
    loop {
        let mut line = String::new();
        match reader.read_line(&mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    break;
                }
                if let Some((k, v)) = trimmed.split_once(':') {
                    if k.eq_ignore_ascii_case("Range") {
                        range_header = Some(v.trim().to_string());
                    }
                }
            }
        }
    }

    if method != "GET" && method != "HEAD" {
        send_text(
            &mut stream,
            "405 Method Not Allowed",
            "text/plain",
            "Method Not Allowed",
        );
        return;
    }

    if raw_path == "/" || raw_path == "/index.html" {
        send_text(
            &mut stream,
            "200 OK",
            "text/html; charset=utf-8",
            PHONE_WEB_HTML,
        );
        return;
    }

    if raw_path == "/api/files" {
        let busy = is_download_active();
        let files: Vec<_> = list_media_files()
            .into_iter()
            .map(|f| {
                json!({
                    "name": f.name,
                    "size_mb": format!("{:.1}", f.size_bytes as f64 / (1024.0 * 1024.0)),
                    "modified": f.modified_secs,
                    "ext": f.ext,
                    "download_url": format!("/download/{}", percent_encode(&f.name)),
                })
            })
            .collect();

        let body = json!({ "files": files, "busy": busy }).to_string();
        send_text(
            &mut stream,
            "200 OK",
            "application/json; charset=utf-8",
            &body,
        );
        return;
    }

    if let Some(encoded_name) = raw_path.strip_prefix("/download/") {
        let decoded = percent_decode(encoded_name);
        if decoded.is_empty()
            || decoded.contains('/')
            || decoded.contains('\\')
            || decoded.contains("..")
        {
            send_text(&mut stream, "400 Bad Request", "text/plain", "Invalid filename");
            return;
        }

        let cfg = load_config();
        let dir = get_effective_download_dir(&cfg);
        let file_path: PathBuf = dir.join(&decoded);
        if !file_path.is_file() {
            send_text(&mut stream, "404 Not Found", "text/plain", "File not found");
            return;
        }

        stream_file(
            &mut stream,
            &file_path,
            &decoded,
            range_header.as_deref(),
            method == "HEAD",
        );
        return;
    }

    send_text(&mut stream, "404 Not Found", "text/plain", "Not found");
}

fn send_text(stream: &mut TcpStream, status: &str, content_type: &str, body: &str) {
    let header = format!(
        "HTTP/1.1 {status}\r\n\
         Content-Type: {content_type}\r\n\
         Content-Length: {}\r\n\
         Cache-Control: no-store\r\n\
         Connection: close\r\n\
         \r\n",
        body.len()
    );
    let _ = stream.write_all(header.as_bytes());
    let _ = stream.write_all(body.as_bytes());
    let _ = stream.flush();
}

fn write_all_retry(stream: &mut TcpStream, mut buf: &[u8]) -> std::io::Result<()> {
    while !buf.is_empty() {
        match stream.write(buf) {
            Ok(0) => return Err(std::io::Error::new(ErrorKind::WriteZero, "write zero")),
            Ok(n) => buf = &buf[n..],
            Err(ref e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

fn stream_file(
    stream: &mut TcpStream,
    path: &PathBuf,
    filename: &str,
    range_header: Option<&str>,
    head_only: bool,
) {
    let mut file = match File::open(path) {
        Ok(f) => f,
        Err(_) => {
            send_text(
                stream,
                "500 Internal Server Error",
                "text/plain",
                "Cannot open file",
            );
            return;
        }
    };

    let total_size = file.metadata().map(|m| m.len()).unwrap_or(0);
    let content_type = match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("mp3") => "audio/mpeg",
        Some("mp4") => "video/mp4",
        Some("m4a") => "audio/mp4",
        Some("wav") => "audio/wav",
        Some("flac") => "audio/flac",
        _ => "application/octet-stream",
    };

    let safe_ascii_name: String = filename
        .chars()
        .map(|c| if c == '"' || c == '\\' { '_' } else { c })
        .collect();

    let (status_line, start, end, extra_headers) = match range_header
        .and_then(|r| parse_range_header(r, total_size))
    {
        Some((s, e)) => (
            "HTTP/1.1 206 Partial Content",
            s,
            e,
            format!("Content-Range: bytes {s}-{e}/{total_size}\r\n"),
        ),
        None => {
            let e = total_size.saturating_sub(1);
            ("HTTP/1.1 200 OK", 0, e, String::new())
        }
    };

    let content_length = if total_size == 0 { 0 } else { end - start + 1 };

    let header = format!(
        "{status_line}\r\n\
         Content-Type: {content_type}\r\n\
         Accept-Ranges: bytes\r\n\
         Content-Length: {content_length}\r\n\
         {extra_headers}\
         Content-Disposition: attachment; filename=\"{safe_ascii_name}\"; filename*=UTF-8''{}\r\n\
         Connection: close\r\n\
         \r\n",
        percent_encode(filename)
    );

    if write_all_retry(stream, header.as_bytes()).is_err() {
        return;
    }

    if head_only || content_length == 0 {
        let _ = stream.flush();
        return;
    }

    if file.seek(SeekFrom::Start(start)).is_err() {
        return;
    }

    let mut remaining = content_length;
    let mut buf = [0u8; 64 * 1024];
    while remaining > 0 {
        let to_read = (remaining as usize).min(buf.len());
        match file.read(&mut buf[..to_read]) {
            Ok(0) => break,
            Ok(n) => {
                if write_all_retry(stream, &buf[..n]).is_err() {
                    break;
                }
                remaining -= n as u64;
            }
            Err(ref e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
    let _ = stream.flush();
}

const PHONE_WEB_HTML: &str = r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="UTF-8" />
<meta name="viewport" content="width=device-width, initial-scale=1.0, maximum-scale=1.0" />
<title>MP3 Downloader · Phone Receiver</title>
<style>
  :root {
    --bg: #0f0f14;
    --card: #17171f;
    --well: #0b0b0f;
    --pill: #22222e;
    --border: #262634;
    --text: #eceef4;
    --muted: #8e92a4;
    --accent: #7c9bff;
    --green: #4ade80;
  }
  * { box-sizing: border-box; margin: 0; padding: 0; }
  body {
    background: var(--bg);
    color: var(--text);
    font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif;
    padding: 18px;
    max-width: 620px;
    margin: 0 auto;
  }
  .header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-bottom: 14px;
  }
  .title { font-size: 20px; font-weight: 700; }
  .badge {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    background: var(--card);
    border: 1px solid var(--border);
    border-radius: 999px;
    padding: 5px 11px;
    font-size: 12px;
    color: var(--muted);
  }
  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--green);
  }
  .toggle-card {
    background: var(--card);
    border: 1px solid var(--border);
    border-radius: 14px;
    padding: 12px 14px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-bottom: 14px;
  }
  .toggle-info small {
    display: block;
    color: var(--muted);
    font-size: 12px;
    margin-top: 2px;
  }
  .switch {
    position: relative;
    width: 46px;
    height: 26px;
    flex-shrink: 0;
  }
  .switch input { opacity: 0; width: 0; height: 0; }
  .slider {
    position: absolute;
    inset: 0;
    background: var(--pill);
    border-radius: 999px;
    border: 1px solid var(--border);
    cursor: pointer;
    transition: 0.2s;
  }
  .slider:before {
    content: "";
    position: absolute;
    height: 18px;
    width: 18px;
    left: 3px;
    bottom: 3px;
    background: var(--text);
    border-radius: 50%;
    transition: 0.2s;
  }
  input:checked + .slider {
    background: var(--accent);
    border-color: var(--accent);
  }
  input:checked + .slider:before {
    transform: translateX(20px);
    background: #0b0b10;
  }
  .list { display: flex; flex-direction: column; gap: 10px; }
  .track {
    background: var(--card);
    border: 1px solid var(--border);
    border-radius: 14px;
    padding: 12px 14px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }
  .track-meta { min-width: 0; flex: 1; }
  .track-name {
    font-size: 14px;
    font-weight: 600;
    word-break: break-word;
    line-height: 1.3;
  }
  .track-sub {
    font-size: 12px;
    color: var(--muted);
    margin-top: 4px;
  }
  .dl-btn {
    background: var(--accent);
    color: #0b0b10;
    text-decoration: none;
    font-size: 13px;
    font-weight: 700;
    padding: 8px 14px;
    border-radius: 999px;
    white-space: nowrap;
    flex-shrink: 0;
  }
  .empty {
    background: var(--well);
    border: 1px solid var(--border);
    border-radius: 14px;
    padding: 28px 16px;
    text-align: center;
    color: var(--muted);
    font-size: 13px;
  }
  .toast {
    position: fixed;
    bottom: 18px;
    left: 50%;
    transform: translateX(-50%);
    background: var(--card);
    border: 1px solid var(--accent);
    color: var(--text);
    padding: 9px 16px;
    border-radius: 999px;
    font-size: 13px;
    display: none;
    box-shadow: 0 10px 30px rgba(0,0,0,0.5);
  }
</style>
</head>
<body>
  <div class="header">
    <div class="title">Phone Receiver</div>
    <div class="badge"><span class="dot"></span>Wi-Fi Connected</div>
  </div>

  <div class="toggle-card">
    <div class="toggle-info">
      <strong>Auto-receive new tracks</strong>
      <small>Automatically downloads new songs as they finish on PC</small>
    </div>
    <label class="switch">
      <input type="checkbox" id="autoToggle" />
      <span class="slider"></span>
    </label>
  </div>

  <div id="trackList" class="list">
    <div class="empty">Loading tracks...</div>
  </div>

  <div id="toast" class="toast"></div>

<script>
  let knownFiles = null;
  const autoToggle = document.getElementById('autoToggle');
  autoToggle.checked = localStorage.getItem('autoReceive') === '1';
  autoToggle.addEventListener('change', () => {
    localStorage.setItem('autoReceive', autoToggle.checked ? '1' : '0');
  });

  function showToast(msg) {
    const t = document.getElementById('toast');
    t.textContent = msg;
    t.style.display = 'block';
    setTimeout(() => { t.style.display = 'none'; }, 3200);
  }

  function triggerDownload(url, name) {
    const a = document.createElement('a');
    a.href = url;
    a.download = name;
    document.body.appendChild(a);
    a.click();
    a.remove();
  }

  function escapeHtml(s) {
    return s.replace(/[&<>"']/g, c => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
  }

  async function refresh() {
    try {
      const res = await fetch('/api/files');
      const data = await res.json();
      const files = data.files || [];

      if (knownFiles === null) {
        knownFiles = new Set(files.map(f => f.name));
      } else if (!data.busy) {
        for (const f of files) {
          if (!knownFiles.has(f.name)) {
            knownFiles.add(f.name);
            if (autoToggle.checked) {
              showToast('Receiving: ' + f.name);
              triggerDownload(f.download_url, f.name);
            } else {
              showToast('New track ready: ' + f.name);
            }
          }
        }
      } else {
        showToast('Downloading on PC...');
      }

      const list = document.getElementById('trackList');
      if (files.length === 0) {
        list.innerHTML = '<div class="empty">No tracks in your download folder yet.</div>';
        return;
      }

      list.innerHTML = files.map(f => `
        <div class="track">
          <div class="track-meta">
            <div class="track-name">${escapeHtml(f.name)}</div>
            <div class="track-sub">${f.ext.toUpperCase()} · ${f.size_mb} MB</div>
          </div>
          <a class="dl-btn" href="${f.download_url}" download="${escapeHtml(f.name)}">Save</a>
        </div>
      `).join('');
    } catch (e) {}
  }

  refresh();
  setInterval(refresh, 2000);
</script>
</body>
</html>
"#;
