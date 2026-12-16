# How Rustube Was Built: Human Direction vs. AI Execution

Rustube was built with **zero prior knowledge of Rust**.

Instead of writing Rust syntax by hand, I approached this project as a **Product Architect and Systems Director**—defining the problem, designing the user experience, breaking the system into clean modules, and steering an AI coding assistant through iterative testing and refinement.

---

## Why This Approach Worked

Many people assume you need to master a language's syntax before you can ship native software in it. Rust is notoriously strict with ownership, lifetimes, and Windows GUI/WebView bindings. Rather than getting bogged down in boilerplate, I focused on the things that actually determine whether a tool is useful:

1. **Clear Problem Definition**: I wanted a fast, clutter-free YouTube desktop experience paired with an instant MP3/MP4 downloader—without sketchy web converters or bloated browser extensions.
2. **Modular System Design**: Instead of cramming everything into one messy script, I split the vision into two focused apps:
   - **`mp3-downloader`**: The core engine (GUI + CLI + first-run Setup Wizard + `yt-dlp` orchestration).
   - **`youtube-app`**: A minimal native WebView shell with a custom dark topbar and one-click download triggers.
3. **Seamless Integration**: Rather than relying on copy-pasting URLs back and forth, I designed a direct bridge between the two apps (`127.0.0.1:47821` via MCP JSON-RPC) and a frictionless way to move songs to a phone over local Wi-Fi using a QR code (`0.0.0.0:47822`).
4. **Relentless UX & Edge-Case Testing**: Every feature was tested end-to-end on Windows, with feedback fed back into the AI to tighten layouts, handle missing dependencies (`yt-dlp.exe`), and polish the dark-mode UI.

---

## Division of Responsibilities

| Area | What I Made (Human) | What the AI Made (Assistant) |
| :--- | :--- | :--- |
| **Product Vision & Scope** | Defined the two-app Rustube concept, target workflows, and feature set | Translated requirements into two Cargo projects (`youtube-app` & `mp3-downloader`) |
| **System Architecture** | Decided to decouple the browser wrapper from the downloader and connect them locally | Implemented the `127.0.0.1:47821` Streamable HTTP MCP JSON-RPC 2.0 server and client bridge |
| **UI / UX Design** | Directed the dark-mode aesthetic, custom frameless YouTube topbar, one-click MP3/MP4 pill buttons, and uncluttered layout | Wrote the HTML/CSS/JS topbar, `tao`/`wry` window management, and `eframe`/`egui` interface |
| **Setup & Onboarding** | Designed the zero-friction onboarding flow (auto-detecting/downloading `yt-dlp`, folder picker, naming templates, desktop shortcut) | Implemented `setup.rs`, `config.rs`, `setup.bat`, `setup.ps1`, and `create_shortcut.ps1` |
| **Mobile Workflow** | Came up with the LAN Wi-Fi transfer + QR code idea to get MP3s onto a phone without cables | Built `phone_server.rs` (`0.0.0.0:47822`) with local IP detection, HTTP file serving, and `qrcode` rendering |
| **Rust Implementation** | **0 lines of Rust written from prior knowledge** — guided via prompts, reviews, and live testing | Authored all Rust source files, `Cargo.toml` dependencies, `build.rs` resource embedding, and compiler-error fixes |

---

## Key Takeaway

Having **zero knowledge of Rust** didn't stop the project from shipping native Windows binaries with a custom WebView, an `egui` desktop interface, a CLI, a local JSON-RPC server, and a LAN HTTP file server.

The bottleneck in modern software isn't memorizing syntax—it's **knowing what to build, how the pieces should talk to each other, and refusing to settle on a clunky user experience**.
