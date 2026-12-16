use mp3_downloader::config::{
    download_yt_dlp, find_yt_dlp, get_base_dir, load_config, save_config, AppConfig,
    YTDLP_GITHUB_URL,
};
use mp3_downloader::downloader::{download_media, extract_urls, get_target_dir, MediaFormat};
use mp3_downloader::setup::run_setup_wizard;
use std::io::{self, Write};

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

fn get_clipboard_text() -> String {
    arboard::Clipboard::new()
        .ok()
        .and_then(|mut cb| cb.get_text().ok())
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

fn ensure_ytdlp_available(cfg: &mut AppConfig) -> bool {
    if find_yt_dlp(cfg).is_some() {
        return true;
    }

    println!("=======================================================");
    println!("  [!] Dependency Notice: yt-dlp was not found!");
    println!("  Official source: {YTDLP_GITHUB_URL}");
    println!("=======================================================");
    let ans = safe_input("\nWould you like to download yt-dlp.exe now? [Y/n]: ", "y").to_lowercase();
    if ans == "n" {
        println!("\nPlease install yt-dlp manually: {YTDLP_GITHUB_URL}");
        println!("Or run 'setup.bat' to configure.");
        return false;
    }

    println!("\nDownloading yt-dlp.exe from GitHub releases...");
    let target_path = get_base_dir().join("yt-dlp.exe");
    let res = download_yt_dlp(Some(target_path), |down, tot, msg| {
        if tot > 0 {
            let pct = (down as f64 / tot as f64) * 100.0;
            print!(
                "\r  Downloading: {:5.1}% ({:.1} MB / {:.1} MB)",
                pct,
                down as f64 / (1024.0 * 1024.0),
                tot as f64 / (1024.0 * 1024.0)
            );
            let _ = io::stdout().flush();
        } else {
            print!("\r  {msg}");
            let _ = io::stdout().flush();
        }
    });
    println!();

    match res {
        Ok(saved_path) => {
            println!("  [OK] yt-dlp.exe downloaded successfully!");
            cfg.ytdlp_path = saved_path.to_string_lossy().to_string();
            let _ = save_config(cfg);
            true
        }
        Err(err) => {
            println!("  [ERROR] {err}");
            false
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();

    if args.iter().any(|a| a == "--setup" || a.eq_ignore_ascii_case("setup")) {
        run_setup_wizard();
        return;
    }

    let mut cfg = load_config();
    let mut force_mode: Option<MediaFormat> = None;
    let mut custom_target_dir: Option<String> = None;
    let mut filtered_args: Vec<String> = Vec::new();

    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        match arg.as_str() {
            "--video" | "-v" => force_mode = Some(MediaFormat::Mp4),
            "--audio" | "-a" | "--mp3" => force_mode = Some(MediaFormat::Mp3),
            "--dir" | "-d" if i + 1 < args.len() => {
                custom_target_dir = Some(args[i + 1].clone());
                i += 1;
            }
            _ => filtered_args.push(arg.clone()),
        }
        i += 1;
    }

    let mode = force_mode.unwrap_or_else(|| MediaFormat::from_str_lossy(&cfg.default_format));
    let target_folder = get_target_dir(custom_target_dir.as_deref());

    println!("============================================================");
    println!("       INSTANT MEDIA DOWNLOADER ({})", mode.display_upper());
    println!(" Output folder: {}", target_folder.display());
    println!(" Naming format: {}", cfg.naming_template);
    println!("============================================================");

    if !ensure_ytdlp_available(&mut cfg) {
        safe_input("\nPress Enter to close...", "");
        return;
    }

    let mut urls = if !filtered_args.is_empty() {
        extract_urls(&filtered_args.join(" "))
    } else {
        Vec::new()
    };

    if urls.is_empty() {
        let clip = get_clipboard_text();
        let extracted_clip = if !clip.is_empty() {
            extract_urls(&clip)
        } else {
            Vec::new()
        };

        if !extracted_clip.is_empty() {
            println!("\n[Clipboard detected]: {}", extracted_clip[0]);
            let ans = safe_input(
                "Press [Enter] to download this, or type/paste new URL(s): ",
                "",
            );
            if ans.is_empty() {
                urls = extracted_clip;
            } else {
                urls = extract_urls(&ans);
            }
        } else {
            let ans = safe_input("\nEnter URL(s) to download: ", "");
            urls = extract_urls(&ans);
        }
    }

    if urls.is_empty() {
        println!("No URLs entered. Exiting.");
        safe_input("\nPress Enter to close...", "");
        return;
    }

    println!(
        "\nDownloading {} item(s) as {}...",
        urls.len(),
        mode.display_upper()
    );
    match download_media(
        &urls,
        Some(mode),
        |line| println!("{line}"),
        true,
        custom_target_dir.as_deref(),
        Some(&cfg),
    ) {
        Ok(_) => println!("\nAll downloads finished successfully!"),
        Err(err) => println!("\nFinished with notice: {err}"),
    }

    safe_input("\nPress Enter to close...", "");
}
