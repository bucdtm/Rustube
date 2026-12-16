# Rustube

A lightweight, native Windows desktop suite for browsing YouTube and downloading MP3 audio or MP4 video—built in Rust.

Rustube consists of two decoupled applications that work together seamlessly over a local **MCP (Model Context Protocol)** bridge:

1. **[`youtube-app`](./youtube-app)** — A minimalist native WebView desktop wrapper for YouTube (`tao` + `wry`) with a custom dark titlebar and one-click **MP3** / **MP4** download buttons.
2. **[`mp3-downloader`](./mp3-downloader)** — A fast `yt-dlp`-powered downloader featuring an `egui` dark-mode GUI, a CLI + interactive Setup Wizard, a local MCP JSON-RPC 2.0 server, and a Wi-Fi Phone Transfer server with QR code pairing.

> Curious how this was built with **zero prior Rust knowledge**? Read [**`AI_PROCESS.md`**](./AI_PROCESS.md) for the breakdown of human product direction vs. AI implementation.

---

## Architecture Overview

```text
+-----------------------------------+        POST /mcp (127.0.0.1:47821)       +-----------------------------------+
|            youtube-app            |  ------------------------------------->  |          mp3-downloader           |
|  (tao + wry WebView + Topbar UI)  |                                          |  (egui GUI + CLI + Setup Wizard)  |
+-----------------------------------+                                          +-----------------------------------+
                                                                                                 |
                                                                                                 v
                                                                               +-----------------------------------+
                                                                               |   Wi-Fi Phone Receiver (:47822)   |
                                                                               |  (QR Code + LAN HTTP File Share)  |
                                                                               +-----------------------------------+
```

---

## Projects Included

### 1. `youtube-app`
A custom-framed desktop YouTube client built with `tao` and `wry`:
- **Custom Dark Topbar**: Frameless window with brand badge, Back / Forward / Reload navigation, drag region, and window controls.
- **One-Click MP3 & MP4**: Automatically detects when you're watching a YouTube video or Short and enables the **MP3** / **MP4** buttons.
- **MCP Integration**: Sends the active video URL and desired format to `mp3-downloader` over `127.0.0.1:47821` (and can launch `mp3-downloader.exe` if it isn't running yet).

### 2. `mp3-downloader`
A standalone Rust media downloader (`mp3-downloader.exe` GUI + `mp3-cli.exe` CLI):
- **Dark-Mode GUI (`eframe` / `egui`)**: Paste or receive URLs, switch between MP3 (audio) and MP4 (video), track progress, and manage settings.
- **CLI & Setup Wizard (`mp3-cli`)**:
  - Detects or automatically downloads `yt-dlp.exe` from the official GitHub releases.
  - Configures download directory, optional date-based subfolders, filename templates, metadata/thumbnail embedding, and Desktop shortcut creation.
- **Local MCP Server (`src/mcp.rs`)**: Listens on `127.0.0.1:47821` (`POST /mcp`) using Streamable HTTP JSON-RPC 2.0 so `youtube-app` or AI agents can queue downloads.
- **Wi-Fi Phone Transfer (`src/phone_server.rs`)**: Serves downloaded files on `0.0.0.0:47822` with an in-app QR code so you can download tracks straight to your phone over local Wi-Fi.

See [`mp3-downloader/README.md`](./mp3-downloader/README.md) for detailed usage, CLI commands, and setup scripts.

---

## Building from Source

### Prerequisites
- [Rust toolchain](https://rustup.rs/) (`cargo`, `rustc`)
- Windows (for `winresource` icon embedding and WebView2 runtime used by `wry`)
- `yt-dlp` (or let `mp3-cli --setup` download `yt-dlp.exe` automatically)

### Build `mp3-downloader`
```powershell
cd mp3-downloader
cargo build --release
```
Outputs:
- `mp3-downloader/target/release/mp3-downloader.exe` (GUI)
- `mp3-downloader/target/release/mp3-cli.exe` (CLI + Setup Wizard)

### Build `youtube-app`
```powershell
cd youtube-app
cargo build --release
```
Output:
- `youtube-app/target/release/youtube-app.exe`

> **Note:** In `youtube-app/src/main.rs`, `MP3_DOWNLOADER_EXE` is currently pointed at `C:\Users\Admin\Tools\mp3-downloader\mp3-downloader.exe` for auto-launching the downloader when it isn't already running. Update that constant if you place `mp3-downloader.exe` elsewhere.

---

## License

This repository is licensed under the terms of the [LICENSE](./LICENSE) file.
