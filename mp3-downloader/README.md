# Instant MP3 & Media Downloader (Rust)

A fast, standalone YouTube & media downloader written in Rust with both a dark-mode `egui` GUI (`mp3-downloader.exe`) and a native CLI + Setup Wizard (`mp3-cli.exe`).

---

## 🚀 Quick Setup

Run any of the following to start the Setup Wizard:
- Double-click **`setup.bat`** (or `setup.ps1` in PowerShell)
- Or run in terminal: `mp3-cli --setup` (or `mp3 setup`)

### What the Setup does:
1. **Checks for `yt-dlp`**:
   - Detects if `yt-dlp` or `yt-dlp.exe` is installed in PATH or locally.
   - If missing, prompts to automatically download standalone `yt-dlp.exe` directly from the official [yt-dlp GitHub Repository](https://github.com/yt-dlp/yt-dlp).
2. **Prompts for Download Route (Folder)**:
   - Choose Desktop, Music, Downloads, or enter any custom folder path (supports native folder picker via `browse`).
   - Option to organize downloads into daily subfolders.
3. **Prompts How to Save Files**:
   - **Naming template**: Song Title only, Artist - Title, Title + Video ID, or custom pattern.
   - **Default format**: High quality MP3 (audio) or best quality MP4 (video).
   - **Tags & Cover art**: Option to embed track metadata and thumbnails.
4. **Desktop Shortcut**:
   - Automatically generates a Desktop shortcut pointing directly to `mp3-downloader.exe`.

---

## 💻 How to Use

### 1. Graphical Interface (GUI)
- Double-click **`mp3-downloader.exe`**, the **`MP3 Downloader`** desktop shortcut, or **`mp3.cmd`**.
- Switch easily between **MP3 (Audio)** and **MP4 (Video)**.
- Change the download route on the fly or click **Settings** to update file naming patterns and options.

### 2. Command Line (CLI)
- Download URL:
  ```cmd
  mp3 https://www.youtube.com/watch?v=...
  ```
- Download as Video (MP4):
  ```cmd
  mp3 -v https://www.youtube.com/watch?v=...
  ```
- Re-run setup wizard:
  ```cmd
  mp3 setup
  ```

---

## 🛠️ Building from Source

```powershell
cargo build --release
```
The compiled binaries will be in `target/release/mp3-downloader.exe` and `target/release/mp3-cli.exe`.
