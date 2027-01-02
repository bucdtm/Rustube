# Rustube

A lightweight, native desktop YouTube client for Windows built with **Rust**, `tao`, and `wry`.

## Features

- **Native WebView window.** Wraps YouTube in a dedicated desktop window using `tao` and `wry` without bundling Chromium.
- **Discord Rich Presence.** Live watching/listening status powered by `discord-rich-presence`.
- **Notchi / Blood bridge.** Native bridge (`notchi_bridge.rs`) for integration and media recognition with [`notchibutbetter`](https://github.com/bucdtm/notchibutbetter) (`blood` branch).
- **Windows taskbar integration.** Custom taskbar controls and native Windows shell integration (`taskbar.rs`).
- **Installer support.** Includes `installer.nsi` (NSIS) and custom icon assets (`rustube.ico`).

## Build from source

Prerequisites: [Rust toolchain](https://rustup.rs/) (edition 2024) on Windows 10/11.

```powershell
cargo build --release
```

The compiled executable will be in `target/release/rustube.exe`.

## How it was made

Rustube is written in **Rust** by **bucdtm** as a focused, low-overhead Windows desktop wrapper for YouTube:

- **`src/main.rs`** — Window lifecycle, WebView setup (`tao`/`wry`), and main event loop.
- **`src/discord_rpc.rs`** — Discord Rich Presence updates for active playback.
- **`src/notchi_bridge.rs`** — Bridge connecting Rustube playback state to the `notchibutbetter` (`blood`) desktop notch.
- **`src/taskbar.rs`** — Windows taskbar integration via the `windows` crate.
- **`build.rs` & `installer.nsi`** — Windows resource embedding (icon) and NSIS installer script.
