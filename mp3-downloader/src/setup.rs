use crate::config::{
    download_yt_dlp, expand_path, find_yt_dlp, get_base_dir, load_config, save_config, AppConfig,
    NAMING_TEMPLATES, YTDLP_GITHUB_URL,
};
use std::fs;
use std::io::{self, Write};
use std::process::Command;
use std::time::Instant;

fn safe_input(prompt: &str, default: &str) -> String {
    print!("{prompt}");
    let _ = io::stdout().flush();
    let mut line = String::new();
    match io::stdin().read_line(&mut line) {
        Ok(0) | Err(_) => {
            println!();
            default.to_string()
        }
        Ok(_) => {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                default.to_string()
            } else {
                trimmed.to_string()
            }
        }
    }
}

fn progress_bar(downloaded: u64, total: u64, msg: &str) {
    if total > 0 {
        let percent = ((downloaded as f64 / total as f64) * 100.0).min(100.0);
        let bar_len = 30usize;
        let filled = ((bar_len as f64 * downloaded as f64 / total as f64) as usize).min(bar_len);
        let arrow = if filled < bar_len { ">" } else { "" };
        let empty = if filled < bar_len {
            bar_len - filled - 1
        } else {
            0
        };
        let bar = format!("{}{}{}", "=".repeat(filled), arrow, " ".repeat(empty));
        let mb_down = downloaded as f64 / (1024.0 * 1024.0);
        let mb_tot = total as f64 / (1024.0 * 1024.0);
        print!("\r  [{bar}] {percent:5.1}% ({mb_down:5.1} / {mb_tot:5.1} MB)");
        let _ = io::stdout().flush();
    } else {
        print!("\r  {msg}");
        let _ = io::stdout().flush();
    }
}

fn check_and_setup_ytdlp(cfg: &mut AppConfig) {
    println!("[Step 1/4] Checking yt-dlp dependency...");
    println!("{}", "-".repeat(65));

    let current_ytdlp = find_yt_dlp(cfg);
    let mut need_download = false;

    if let Some(ref ytdlp_path) = current_ytdlp {
        let version_str = Command::new(ytdlp_path)
            .arg("--version")
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Unknown version".to_string());

        println!(
            "  [OK] yt-dlp found: {} ({})",
            ytdlp_path.display(),
            version_str
        );
        let ans = safe_input(
            "  Do you want to re-download / update yt-dlp.exe to the local folder? [y/N]: ",
            "n",
        )
        .to_lowercase();
        if ans == "y" {
            need_download = true;
        }
    } else {
        println!("  [!] yt-dlp was NOT found on your system!");
        println!("      Official repository: {YTDLP_GITHUB_URL}");
        println!("      yt-dlp is required to fetch and convert media.");
        println!();
        println!("      Installation options:");
        println!("        - Auto-download: Download standalone yt-dlp.exe directly (Recommended)");
        println!("        - Winget:        winget install yt-dlp");
        println!("        - Pip:           pip install yt-dlp");
        println!();
        let ans = safe_input(
            "  Would you like to automatically download yt-dlp.exe now? [Y/n]: ",
            "y",
        )
        .to_lowercase();
        if ans != "n" {
            need_download = true;
        } else {
            println!("  Please install yt-dlp manually: {YTDLP_GITHUB_URL}");
        }
    }

    if need_download {
        println!();
        println!("  Connecting to GitHub releases...");
        let target_exe = get_base_dir().join("yt-dlp.exe");
        let start = Instant::now();
        let res = download_yt_dlp(Some(target_exe.clone()), |d, t, m| progress_bar(d, t, m));
        println!();

        match res {
            Ok(saved_path) => {
                let elapsed = start.elapsed().as_secs_f64().max(0.1);
                println!("  [OK] yt-dlp.exe successfully downloaded! ({elapsed:.1}s)");
                cfg.ytdlp_path = saved_path.to_string_lossy().to_string();
            }
            Err(err) => {
                println!("  [ERROR] {err}");
                println!("  You can download it manually from: {YTDLP_GITHUB_URL}");
            }
        }
    }

    println!();
    if let Ok(ffmpeg_path) = which::which("ffmpeg") {
        println!(
            "  [OK] ffmpeg found: {} (High quality MP3 audio conversion supported)",
            ffmpeg_path.display()
        );
    } else {
        println!("  [INFO] ffmpeg is not in PATH. yt-dlp recommends ffmpeg to convert to MP3.");
        println!("         To install ffmpeg on Windows, run in terminal: winget install Gyan.FFmpeg");
    }
    println!();
}

fn ask_download_route(cfg: &mut AppConfig) {
    println!("[Step 2/4] Configure Destination Route (Folder)");
    println!("{}", "-".repeat(65));

    let desktop_default = dirs::desktop_dir()
        .unwrap_or_else(|| get_base_dir())
        .join("MP3_Downloads");
    let music_default = dirs::audio_dir().unwrap_or_else(|| desktop_default.clone());
    let downloads_default = dirs::download_dir().unwrap_or_else(|| desktop_default.clone());

    println!("Where would you like to save downloaded media?");
    println!(
        "  [1] Desktop / MP3_Downloads  ({})",
        desktop_default.display()
    );
    println!("  [2] User Music folder        ({})", music_default.display());
    println!(
        "  [3] User Downloads folder    ({})",
        downloads_default.display()
    );
    println!("  [4] Custom folder path       (Enter custom path or 'browse')");
    println!("  Currently set to: {}", cfg.download_dir);
    println!();

    let choice = safe_input("Select destination option [1-4, Default=1]: ", "1");

    let selected_dir = match choice.as_str() {
        "2" => music_default,
        "3" => downloads_default,
        "4" => {
            let custom = safe_input(
                "Enter full folder path (or type 'browse' for folder picker): ",
                "",
            );
            if custom.eq_ignore_ascii_case("browse") {
                if let Some(picked) = rfd::FileDialog::new()
                    .set_title("Select Download Destination Folder")
                    .pick_folder()
                {
                    picked
                } else {
                    println!("  No folder picked. Keeping default.");
                    desktop_default
                }
            } else if !custom.is_empty() {
                expand_path(&custom)
            } else {
                desktop_default
            }
        }
        _ => desktop_default,
    };

    match fs::create_dir_all(&selected_dir) {
        Ok(_) => println!("  [OK] Destination route verified: {}", selected_dir.display()),
        Err(e) => println!(
            "  [!] Warning creating directory: {e}. Path will be created on first download."
        ),
    }

    cfg.download_dir = selected_dir.to_string_lossy().to_string();

    println!();
    let date_ans = safe_input(
        "Organize files into daily subfolders (e.g. gofile2026-11-05)? [y/N]: ",
        "n",
    )
    .to_lowercase();
    cfg.organize_by_date = date_ans == "y";
    println!();
}

fn ask_saving_options(cfg: &mut AppConfig) {
    println!("[Step 3/4] Configure How to Save Files");
    println!("{}", "-".repeat(65));

    println!("How would you like to name the saved files?");
    println!("  [1] Song Title only          (e.g. \"Bohemian Rhapsody.mp3\")");
    println!("  [2] Artist / Channel - Title (e.g. \"Queen - Bohemian Rhapsody.mp3\")");
    println!("  [3] Title + Video ID         (e.g. \"Bohemian Rhapsody [fJ9rUzIMcZQ].mp3\")");
    println!("  [4] Custom yt-dlp template   (Advanced)");
    println!();

    let choice = safe_input("Select naming format [1-4, Default=1]: ", "1");
    match choice.as_str() {
        "2" => {
            cfg.naming_choice = 2;
            cfg.naming_template = NAMING_TEMPLATES[1].2.to_string();
        }
        "3" => {
            cfg.naming_choice = 3;
            cfg.naming_template = NAMING_TEMPLATES[2].2.to_string();
        }
        "4" => {
            cfg.naming_choice = 4;
            let cust = safe_input(
                "Enter yt-dlp output template (e.g. %(uploader)s/%(title)s.%(ext)s): ",
                "%(title)s.%(ext)s",
            );
            cfg.naming_template = cust;
        }
        _ => {
            cfg.naming_choice = 1;
            cfg.naming_template = NAMING_TEMPLATES[0].2.to_string();
        }
    }

    println!("  [OK] Naming template set to: {}", cfg.naming_template);
    println!();

    println!("Default download format:");
    println!("  [1] Audio Only - MP3 (Highest quality 320kbps) [Default]");
    println!("  [2] Full Video - MP4 (Best quality video + audio)");
    println!();
    let fmt_choice = safe_input("Select default format [1-2, Default=1]: ", "1");
    cfg.default_format = if fmt_choice == "2" {
        "mp4".to_string()
    } else {
        "mp3".to_string()
    };
    println!(
        "  [OK] Default format set to: {}",
        cfg.default_format.to_uppercase()
    );
    println!();

    let meta_ans = safe_input("Embed track metadata (title, artist, album)? [Y/n]: ", "y").to_lowercase();
    cfg.embed_metadata = meta_ans != "n";

    let thumb_ans = safe_input("Embed cover art / thumbnail into file? [Y/n]: ", "y").to_lowercase();
    cfg.embed_thumbnail = thumb_ans != "n";
    println!();
}

fn create_desktop_shortcut() {
    println!("[Step 4/4] Desktop Shortcut");
    println!("{}", "-".repeat(65));
    let ans = safe_input(
        "Create a Desktop shortcut for Instant MP3/Media Downloader? [Y/n]: ",
        "y",
    )
    .to_lowercase();
    if ans == "n" {
        println!("  Skipped shortcut creation.");
        return;
    }

    #[cfg(windows)]
    {
        let base_dir = get_base_dir();
        let gui_exe = base_dir.join("mp3-downloader.exe");
        let target_path = if gui_exe.is_file() {
            gui_exe
        } else {
            base_dir.join("mp3.cmd")
        };

        let desktop = dirs::desktop_dir().unwrap_or_else(|| base_dir.clone());
        let shortcut_path = desktop.join("MP3 Downloader.lnk");

        let ps_script = format!(
            "$wsh = New-Object -ComObject WScript.Shell; \
             $shortcut = $wsh.CreateShortcut('{}'); \
             $shortcut.TargetPath = '{}'; \
             $shortcut.WorkingDirectory = '{}'; \
             $shortcut.Description = 'Instant MP3 & Media Downloader'; \
             $shortcut.IconLocation = '{},0'; \
             $shortcut.Save()",
            shortcut_path.display().to_string().replace('\'', "''"),
            target_path.display().to_string().replace('\'', "''"),
            base_dir.display().to_string().replace('\'', "''"),
            target_path.display().to_string().replace('\'', "''"),
        );

        match Command::new("powershell")
            .args(["-NoProfile", "-Command", &ps_script])
            .output()
        {
            Ok(out) if out.status.success() => {
                println!("  [OK] Shortcut created on Desktop: {}", shortcut_path.display());
            }
            Ok(out) => {
                println!(
                    "  [!] Could not create desktop shortcut: {}",
                    String::from_utf8_lossy(&out.stderr).trim()
                );
            }
            Err(e) => {
                println!("  [!] Could not create desktop shortcut automatically: {e}");
            }
        }
    }
}

pub fn run_setup_wizard() {
    println!("=================================================================");
    println!("        INSTANT MEDIA & MP3 DOWNLOADER - SETUP WIZARD");
    println!("=================================================================");
    println!();

    let mut cfg = load_config();

    check_and_setup_ytdlp(&mut cfg);
    ask_download_route(&mut cfg);
    ask_saving_options(&mut cfg);
    create_desktop_shortcut();

    if let Err(e) = save_config(&cfg) {
        println!("  [ERROR] {e}");
    }

    let ytdlp_src = find_yt_dlp(&cfg)
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "Not found".to_string());

    println!();
    println!("=================================================================");
    println!("                    SETUP COMPLETED!");
    println!("=================================================================");
    println!(" Destination Route: {}", cfg.download_dir);
    println!(
        " Organize by Date:  {}",
        if cfg.organize_by_date { "Yes" } else { "No" }
    );
    println!(" Default Format:    {}", cfg.default_format.to_uppercase());
    println!(" Naming Template:   {}", cfg.naming_template);
    println!(" yt-dlp Source:     {ytdlp_src}");
    println!("=================================================================");
    println!();
    println!("You can now run the downloader:");
    println!("  - GUI: Double-click 'mp3-downloader.exe', 'mp3.cmd', or the Desktop shortcut");
    println!("  - CLI: Run 'mp3-cli <url>' or 'mp3 <url>'");
    println!("  - Re-run setup anytime with 'setup.bat' or 'mp3 setup'");
    println!();
    safe_input("Press [Enter] to exit setup...", "");
}
