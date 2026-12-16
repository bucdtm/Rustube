#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui::{self, Color32, CornerRadius, FontId, RichText, Stroke, Vec2};
use mp3_downloader::config::{
    download_yt_dlp, find_yt_dlp, get_base_dir, get_effective_download_dir, load_config,
    open_folder_in_explorer, save_config, AppConfig, NAMING_TEMPLATES, YTDLP_GITHUB_URL,
};
use mp3_downloader::downloader::{download_media, extract_urls, MediaFormat};
use mp3_downloader::mcp::{start_mcp_server, McpDownloadRequest, MCP_PORT};
use mp3_downloader::phone_server::{get_phone_url, start_phone_server};
use qrcode::{Color as QrColor, QrCode};
use std::collections::VecDeque;
use std::sync::mpsc::{self, Receiver};
use std::thread;

// Minimalistic Midnight Dark Palette
const BG_WINDOW: Color32 = Color32::from_rgb(0x0F, 0x0F, 0x14);
const BG_CARD: Color32 = Color32::from_rgb(0x17, 0x17, 0x1F);
const BG_WELL: Color32 = Color32::from_rgb(0x0B, 0x0B, 0x0F);
const BG_PILL: Color32 = Color32::from_rgb(0x22, 0x22, 0x2E);
const BG_PILL_HOVER: Color32 = Color32::from_rgb(0x2D, 0x2D, 0x3D);
const BORDER_SUBTLE: Color32 = Color32::from_rgb(0x26, 0x26, 0x34);

const TEXT_PRIMARY: Color32 = Color32::from_rgb(0xEC, 0xEE, 0xF4);
const TEXT_MUTED: Color32 = Color32::from_rgb(0x8E, 0x92, 0xA4);
const TEXT_DARK: Color32 = Color32::from_rgb(0x0B, 0x0B, 0x10);

const ACCENT: Color32 = Color32::from_rgb(0x7C, 0x9B, 0xFF);
const STATUS_GREEN: Color32 = Color32::from_rgb(0x4A, 0xDE, 0x80);
const STATUS_AMBER: Color32 = Color32::from_rgb(0xFB, 0xBF, 0x24);
const STATUS_RED: Color32 = Color32::from_rgb(0xF8, 0x71, 0x71);

enum WorkerEvent {
    Log(String),
    Status(String, Color32),
    DownloadFinished(Result<String, String>),
    YtDlpProgress(u64, u64, String),
    YtDlpFinished(Result<String, String>),
}

struct SettingsDraft {
    download_dir: String,
    organize_by_date: bool,
    naming_choice: u8,
    custom_template: String,
    embed_metadata: bool,
    embed_thumbnail: bool,
}

impl SettingsDraft {
    fn from_config(cfg: &AppConfig) -> Self {
        Self {
            download_dir: cfg.download_dir.clone(),
            organize_by_date: cfg.organize_by_date,
            naming_choice: cfg.naming_choice,
            custom_template: if cfg.naming_choice == 4 {
                cfg.naming_template.clone()
            } else {
                "%(uploader)s/%(title)s.%(ext)s".to_string()
            },
            embed_metadata: cfg.embed_metadata,
            embed_thumbnail: cfg.embed_thumbnail,
        }
    }
}

struct Mp3DownloaderApp {
    cfg: AppConfig,
    url_input: String,
    format: MediaFormat,
    auto_open_folder: bool,
    is_downloading: bool,
    is_downloading_ytdlp: bool,
    status_text: String,
    status_color: Color32,
    logs: Vec<String>,
    rx: Option<Receiver<WorkerEvent>>,
    mcp_rx: Receiver<McpDownloadRequest>,
    mcp_active: bool,
    pending_mcp: VecDeque<McpDownloadRequest>,
    phone_active: bool,
    phone_url: String,
    show_phone_qr: bool,
    show_settings: bool,
    settings_draft: SettingsDraft,
    show_ytdlp_prompt: bool,
}

impl Mp3DownloaderApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        Self::configure_theme(&cc.egui_ctx);

        let cfg = load_config();
        let format = MediaFormat::from_str_lossy(&cfg.default_format);
        let settings_draft = SettingsDraft::from_config(&cfg);
        let ytdlp_missing = find_yt_dlp(&cfg).is_none();

        let (mcp_tx, mcp_rx) = mpsc::channel();
        let repaint_ctx = cc.egui_ctx.clone();
        let mcp_active = start_mcp_server(mcp_tx, move || {
            repaint_ctx.request_repaint();
        });
        let phone_active = start_phone_server();
        let phone_url = get_phone_url();

        let mut app = Self {
            cfg,
            url_input: String::new(),
            format,
            auto_open_folder: true,
            is_downloading: false,
            is_downloading_ytdlp: false,
            status_text: "Ready. Paste a link to begin.".to_string(),
            status_color: TEXT_MUTED,
            logs: Vec::new(),
            rx: None,
            mcp_rx,
            mcp_active,
            pending_mcp: VecDeque::new(),
            phone_active,
            phone_url,
            show_phone_qr: false,
            show_settings: false,
            settings_draft,
            show_ytdlp_prompt: ytdlp_missing,
        };

        app.check_initial_clipboard();
        app
    }

    fn configure_theme(ctx: &egui::Context) {
        ctx.set_theme(egui::Theme::Dark);

        let mut style = (*ctx.style()).clone();
        style.spacing.item_spacing = Vec2::new(8.0, 8.0);
        style.spacing.button_padding = Vec2::new(12.0, 6.0);

        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = BG_WINDOW;
        visuals.window_fill = BG_CARD;
        visuals.extreme_bg_color = BG_WELL;
        visuals.faint_bg_color = BG_CARD;

        visuals.window_corner_radius = CornerRadius::same(14);
        visuals.menu_corner_radius = CornerRadius::same(10);
        visuals.window_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);

        visuals.widgets.noninteractive.bg_fill = BG_CARD;
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
        visuals.widgets.noninteractive.corner_radius = CornerRadius::same(10);

        visuals.widgets.inactive.bg_fill = BG_PILL;
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
        visuals.widgets.inactive.corner_radius = CornerRadius::same(8);

        visuals.widgets.hovered.bg_fill = BG_PILL_HOVER;
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT.linear_multiply(0.5));
        visuals.widgets.hovered.corner_radius = CornerRadius::same(8);

        visuals.widgets.active.bg_fill = ACCENT;
        visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, TEXT_DARK);
        visuals.widgets.active.corner_radius = CornerRadius::same(8);

        visuals.selection.bg_fill = ACCENT.linear_multiply(0.28);
        visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT);

        style.visuals = visuals;
        ctx.set_style(style);
    }

    fn check_initial_clipboard(&mut self) {
        if let Ok(mut cb) = arboard::Clipboard::new() {
            if let Ok(clip) = cb.get_text() {
                let urls = extract_urls(&clip);
                if !urls.is_empty() {
                    self.url_input = urls.join("\n");
                    self.status_text = format!(
                        "Detected {} URL(s) from clipboard. Ready to download.",
                        urls.len()
                    );
                    self.status_color = ACCENT;
                }
            }
        }
    }

    fn paste_clipboard(&mut self) {
        match arboard::Clipboard::new().and_then(|mut cb| cb.get_text()) {
            Ok(clip) if !clip.trim().is_empty() => {
                self.url_input = clip.trim().to_string();
                self.status_text = "Clipboard pasted.".to_string();
                self.status_color = TEXT_PRIMARY;
            }
            _ => {
                self.status_text = "Clipboard is empty.".to_string();
                self.status_color = TEXT_MUTED;
            }
        }
    }

    fn start_ytdlp_download(&mut self, ctx: egui::Context) {
        if self.is_downloading_ytdlp {
            return;
        }
        self.show_ytdlp_prompt = false;
        self.is_downloading_ytdlp = true;
        self.status_text = "Downloading yt-dlp.exe from GitHub...".to_string();
        self.status_color = ACCENT;
        self.logs.push(format!(
            "Downloading yt-dlp.exe from {YTDLP_GITHUB_URL}..."
        ));

        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        let target_exe = get_base_dir().join("yt-dlp.exe");
        let mut cfg_clone = self.cfg.clone();

        thread::spawn(move || {
            let res = download_yt_dlp(Some(target_exe), |down, tot, msg| {
                let _ = tx.send(WorkerEvent::YtDlpProgress(down, tot, msg.to_string()));
                ctx.request_repaint();
            });

            match res {
                Ok(saved_path) => {
                    let path_str = saved_path.to_string_lossy().to_string();
                    cfg_clone.ytdlp_path = path_str.clone();
                    let _ = save_config(&cfg_clone);
                    let _ = tx.send(WorkerEvent::YtDlpFinished(Ok(path_str)));
                }
                Err(err) => {
                    let _ = tx.send(WorkerEvent::YtDlpFinished(Err(err)));
                }
            }
            ctx.request_repaint();
        });
    }

    fn start_download(&mut self, ctx: egui::Context) {
        if self.is_downloading || self.is_downloading_ytdlp {
            return;
        }

        let urls = extract_urls(&self.url_input);
        if urls.is_empty() {
            self.status_text = "Please enter or paste at least one valid URL.".to_string();
            self.status_color = STATUS_AMBER;
            return;
        }

        self.is_downloading = true;
        self.logs.clear();
        self.status_text = format!(
            "Starting {} download ({} item{})...",
            self.format.display_upper(),
            urls.len(),
            if urls.len() == 1 { "" } else { "s" }
        );
        self.status_color = ACCENT;

        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);

        let fmt = self.format;
        let open_folder = self.auto_open_folder;
        let cfg_clone = self.cfg.clone();

        thread::spawn(move || {
            let res = download_media(
                &urls,
                Some(fmt),
                |line| {
                    let _ = tx.send(WorkerEvent::Log(line.to_string()));
                    if line.contains("[download]") && line.contains('%') {
                        if let Some(pct) = line.split_whitespace().find(|p| p.contains('%')) {
                            let _ = tx.send(WorkerEvent::Status(
                                format!("Downloading... {pct}"),
                                ACCENT,
                            ));
                        }
                    } else if line.contains("[ExtractAudio]") {
                        let _ = tx.send(WorkerEvent::Status(
                            "Converting to MP3...".to_string(),
                            ACCENT,
                        ));
                    } else if line.contains("[Metadata]") {
                        let _ = tx.send(WorkerEvent::Status(
                            "Embedding metadata...".to_string(),
                            ACCENT,
                        ));
                    } else if line.contains("[Merger]") {
                        let _ = tx.send(WorkerEvent::Status(
                            "Merging video & audio...".to_string(),
                            ACCENT,
                        ));
                    }
                    ctx.request_repaint();
                },
                open_folder,
                None,
                Some(&cfg_clone),
            );

            match res {
                Ok(dest) => {
                    let _ = tx.send(WorkerEvent::DownloadFinished(Ok(
                        dest.display().to_string()
                    )));
                }
                Err(err) => {
                    let _ = tx.send(WorkerEvent::DownloadFinished(Err(err)));
                }
            }
            ctx.request_repaint();
        });
    }

    fn poll_mcp(&mut self, ctx: &egui::Context) {
        while let Ok(req) = self.mcp_rx.try_recv() {
            self.pending_mcp.push_back(req);
        }

        if !self.is_downloading && !self.is_downloading_ytdlp {
            if let Some(req) = self.pending_mcp.pop_front() {
                self.url_input = req.url;
                self.format = req.format;
                if req.auto_start {
                    self.start_download(ctx.clone());
                } else {
                    self.status_text = "Received URL via MCP. Ready to download.".to_string();
                    self.status_color = ACCENT;
                }
            }
        }
    }

    fn poll_worker(&mut self) {
        let mut clear_rx = false;
        if let Some(ref rx) = self.rx {
            while let Ok(ev) = rx.try_recv() {
                match ev {
                    WorkerEvent::Log(line) => self.logs.push(line),
                    WorkerEvent::Status(msg, color) => {
                        self.status_text = msg;
                        self.status_color = color;
                    }
                    WorkerEvent::DownloadFinished(res) => {
                        self.is_downloading = false;
                        clear_rx = true;
                        match res {
                            Ok(dest) => {
                                self.status_text = format!("Done. Saved to {dest}");
                                self.status_color = STATUS_GREEN;
                            }
                            Err(_) => {
                                self.status_text = "Download failed. Check logs below.".to_string();
                                self.status_color = STATUS_RED;
                            }
                        }
                    }
                    WorkerEvent::YtDlpProgress(down, tot, msg) => {
                        if tot > 0 {
                            let pct = (down as f64 / tot as f64) * 100.0;
                            self.status_text = format!("Downloading yt-dlp.exe ({pct:.1}%)...");
                        } else {
                            self.logs.push(msg);
                        }
                    }
                    WorkerEvent::YtDlpFinished(res) => {
                        self.is_downloading_ytdlp = false;
                        clear_rx = true;
                        match res {
                            Ok(path) => {
                                self.cfg.ytdlp_path = path;
                                self.status_text = "yt-dlp.exe installed.".to_string();
                                self.status_color = STATUS_GREEN;
                            }
                            Err(err) => {
                                self.status_text = format!("yt-dlp download failed: {err}");
                                self.status_color = STATUS_RED;
                            }
                        }
                    }
                }
            }
        }
        if clear_rx {
            self.rx = None;
        }
    }

    fn render_settings_window(&mut self, ctx: &egui::Context) {
        let mut open = self.show_settings;
        let mut save_clicked = false;
        let mut cancel_clicked = false;

        egui::Window::new("Settings")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(480.0)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.add_space(4.0);
                ui.label(
                    RichText::new("Destination Route")
                        .size(13.0)
                        .strong()
                        .color(TEXT_PRIMARY),
                );
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.settings_draft.download_dir)
                            .desired_width(355.0)
                            .margin(Vec2::new(8.0, 6.0)),
                    );
                    if ui.button("Browse").clicked() {
                        if let Some(picked) = rfd::FileDialog::new()
                            .set_title("Select Download Destination Folder")
                            .pick_folder()
                        {
                            self.settings_draft.download_dir =
                                picked.to_string_lossy().to_string();
                        }
                    }
                });

                ui.checkbox(
                    &mut self.settings_draft.organize_by_date,
                    "Organize into daily subfolders (gofileYYYY-MM-DD)",
                );
                ui.add_space(8.0);

                ui.label(
                    RichText::new("File Naming")
                        .size(13.0)
                        .strong()
                        .color(TEXT_PRIMARY),
                );
                for &(id, label, _) in NAMING_TEMPLATES {
                    ui.radio_value(&mut self.settings_draft.naming_choice, id, label);
                }
                if self.settings_draft.naming_choice == 4 {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Template:").color(TEXT_MUTED));
                        ui.add(
                            egui::TextEdit::singleline(&mut self.settings_draft.custom_template)
                                .desired_width(330.0)
                                .margin(Vec2::new(8.0, 6.0)),
                        );
                    });
                }

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.checkbox(&mut self.settings_draft.embed_metadata, "Embed metadata");
                    ui.checkbox(&mut self.settings_draft.embed_thumbnail, "Embed cover art");
                });

                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let save_btn = egui::Button::new(
                            RichText::new("Save").strong().color(TEXT_DARK),
                        )
                        .fill(ACCENT)
                        .corner_radius(CornerRadius::same(8));
                        if ui.add(save_btn).clicked() {
                            save_clicked = true;
                        }
                        if ui.button("Cancel").clicked() {
                            cancel_clicked = true;
                        }
                    });
                });
            });

        if save_clicked {
            if !self.settings_draft.download_dir.trim().is_empty() {
                self.cfg.download_dir = self.settings_draft.download_dir.trim().to_string();
            }
            self.cfg.organize_by_date = self.settings_draft.organize_by_date;
            self.cfg.embed_metadata = self.settings_draft.embed_metadata;
            self.cfg.embed_thumbnail = self.settings_draft.embed_thumbnail;
            self.cfg.naming_choice = self.settings_draft.naming_choice;

            if self.settings_draft.naming_choice == 4 {
                let cust = self.settings_draft.custom_template.trim();
                self.cfg.naming_template = if cust.is_empty() {
                    "%(title)s.%(ext)s".to_string()
                } else {
                    cust.to_string()
                };
            } else if let Some((_, _, tpl)) = NAMING_TEMPLATES
                .iter()
                .find(|&&(id, _, _)| id == self.settings_draft.naming_choice)
            {
                self.cfg.naming_template = (*tpl).to_string();
            }

            let _ = save_config(&self.cfg);
            self.status_text = "Settings saved.".to_string();
            self.status_color = STATUS_GREEN;
            self.show_settings = false;
        } else if cancel_clicked || !open {
            self.show_settings = false;
        }
    }

    fn render_ytdlp_prompt(&mut self, ctx: &egui::Context) {
        let mut open = self.show_ytdlp_prompt;
        let mut download_now = false;
        let mut dismiss = false;

        egui::Window::new("yt-dlp Required")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(400.0)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label(
                    RichText::new("yt-dlp was not found on your system.")
                        .color(TEXT_PRIMARY),
                );
                ui.add_space(4.0);
                ui.hyperlink_to(YTDLP_GITHUB_URL, YTDLP_GITHUB_URL);
                ui.add_space(6.0);
                ui.label(
                    RichText::new("Download standalone yt-dlp.exe automatically?")
                        .color(TEXT_MUTED),
                );
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let btn = egui::Button::new(
                            RichText::new("Download yt-dlp.exe")
                                .strong()
                                .color(TEXT_DARK),
                        )
                        .fill(ACCENT)
                        .corner_radius(CornerRadius::same(8));
                        if ui.add(btn).clicked() {
                            download_now = true;
                        }
                        if ui.button("Later").clicked() {
                            dismiss = true;
                        }
                    });
                });
            });

        if download_now {
            self.start_ytdlp_download(ctx.clone());
        } else if dismiss || !open {
            self.show_ytdlp_prompt = false;
            self.status_text =
                "yt-dlp is missing. Run setup.bat or install it manually.".to_string();
            self.status_color = STATUS_AMBER;
        }
    }

    fn render_phone_qr_window(&mut self, ctx: &egui::Context) {
        let mut open = self.show_phone_qr;
        let mut close_clicked = false;

        egui::Window::new("Phone Wi-Fi Receiver")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(340.0)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new("Scan with your phone camera")
                            .size(14.0)
                            .strong()
                            .color(TEXT_PRIMARY),
                    );
                    ui.label(
                        RichText::new("Connect to the same Wi-Fi network")
                            .size(12.0)
                            .color(TEXT_MUTED),
                    );
                    ui.add_space(10.0);

                    if let Ok(code) = QrCode::new(self.phone_url.as_bytes()) {
                        let modules = code.width();
                        let quiet = 2usize;
                        let total_modules = modules + quiet * 2;
                        let cell_size = (210.0_f32 / total_modules as f32).floor().max(4.0_f32);
                        let qr_px = cell_size * total_modules as f32;

                        egui::Frame::new()
                            .fill(Color32::WHITE)
                            .corner_radius(CornerRadius::same(12))
                            .inner_margin(6.0)
                            .show(ui, |ui| {
                                let (rect, _) = ui.allocate_exact_size(
                                    Vec2::splat(qr_px),
                                    egui::Sense::hover(),
                                );
                                let painter = ui.painter();
                                for y in 0..modules {
                                    for x in 0..modules {
                                        if code[(x, y)] == QrColor::Dark {
                                            let min_x = rect.min.x + (x + quiet) as f32 * cell_size;
                                            let min_y = rect.min.y + (y + quiet) as f32 * cell_size;
                                            let cell_rect = egui::Rect::from_min_size(
                                                egui::pos2(min_x, min_y),
                                                Vec2::splat(cell_size),
                                            );
                                            painter.rect_filled(cell_rect, 0.0, Color32::BLACK);
                                        }
                                    }
                                }
                            });
                    }

                    ui.add_space(10.0);

                    egui::Frame::new()
                        .fill(BG_WELL)
                        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Vec2::new(10.0, 6.0))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(&self.phone_url)
                                    .font(FontId::monospace(12.5))
                                    .color(ACCENT),
                            );
                        });

                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        let copy_btn = egui::Button::new(
                            RichText::new("Copy URL").strong().color(TEXT_DARK),
                        )
                        .fill(ACCENT)
                        .corner_radius(CornerRadius::same(8));
                        if ui.add(copy_btn).clicked() {
                            if let Ok(mut cb) = arboard::Clipboard::new() {
                                let _ = cb.set_text(self.phone_url.clone());
                                self.status_text = "Phone receiver URL copied.".to_string();
                                self.status_color = STATUS_GREEN;
                            }
                        }

                        if ui.button("Close").clicked() {
                            close_clicked = true;
                        }
                    });

                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(
                            "Tip: Enable 'Auto-receive' on your phone to save new tracks automatically.",
                        )
                        .size(11.0)
                        .color(TEXT_MUTED),
                    );
                });
            });

        if close_clicked || !open {
            self.show_phone_qr = false;
        }
    }
}

impl eframe::App for Mp3DownloaderApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_worker();
        self.poll_mcp(ctx);

        if self.show_settings {
            self.render_settings_window(ctx);
        }
        if self.show_ytdlp_prompt {
            self.render_ytdlp_prompt(ctx);
        }
        if self.show_phone_qr {
            self.render_phone_qr_window(ctx);
        }

        egui::CentralPanel::default()
            .frame(
                egui::Frame::central_panel(&ctx.style())
                    .fill(BG_WINDOW)
                    .inner_margin(20.0),
            )
            .show(ctx, |ui| {
                // Minimal Header
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("MP3 Downloader")
                            .size(20.0)
                            .strong()
                            .color(TEXT_PRIMARY),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let settings_btn = egui::Button::new(
                            RichText::new("Settings").size(12.5).color(TEXT_PRIMARY),
                        )
                        .fill(BG_PILL)
                        .corner_radius(CornerRadius::same(16));
                        if ui.add(settings_btn).clicked() {
                            self.settings_draft = SettingsDraft::from_config(&self.cfg);
                            self.show_settings = true;
                        }

                        let phone_btn = egui::Button::new(
                            RichText::new("Phone QR")
                                .size(12.5)
                                .color(if self.phone_active { TEXT_PRIMARY } else { TEXT_MUTED }),
                        )
                        .fill(BG_PILL)
                        .corner_radius(CornerRadius::same(16));
                        if ui.add_enabled(self.phone_active, phone_btn).clicked() {
                            self.phone_url = get_phone_url();
                            self.show_phone_qr = true;
                        }

                        if self.mcp_active {
                            egui::Frame::new()
                                .fill(BG_CARD)
                                .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                                .corner_radius(CornerRadius::same(14))
                                .inner_margin(Vec2::new(9.0, 4.0))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 5.0;
                                        ui.label(
                                            RichText::new("●").size(8.0).color(STATUS_GREEN),
                                        );
                                        ui.label(
                                            RichText::new(format!("MCP :{MCP_PORT}"))
                                                .size(11.0)
                                                .color(TEXT_MUTED),
                                        );
                                    });
                                })
                                .response
                                .on_hover_text(format!(
                                    "MCP Server active at http://127.0.0.1:{MCP_PORT}/mcp"
                                ));
                        }
                    });
                });

                ui.add_space(10.0);

                // Route Bar (Rounded Card)
                egui::Frame::new()
                    .fill(BG_CARD)
                    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(Vec2::new(12.0, 8.0))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Save to").size(12.0).color(TEXT_MUTED));
                            let effective = get_effective_download_dir(&self.cfg);
                            let full_path = effective.display().to_string();
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&full_path)
                                        .size(12.5)
                                        .color(TEXT_PRIMARY),
                                )
                                .truncate(),
                            )
                            .on_hover_text(&full_path);

                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let open_btn = egui::Button::new(
                                        RichText::new("Open").size(12.0).color(TEXT_PRIMARY),
                                    )
                                    .fill(BG_PILL)
                                    .corner_radius(CornerRadius::same(14));
                                    if ui.add(open_btn).clicked() {
                                        open_folder_in_explorer(&effective);
                                    }

                                    let change_btn = egui::Button::new(
                                        RichText::new("Change").size(12.0).color(TEXT_PRIMARY),
                                    )
                                    .fill(BG_PILL)
                                    .corner_radius(CornerRadius::same(14));
                                    if ui.add(change_btn).clicked() {
                                        if let Some(picked) = rfd::FileDialog::new()
                                            .set_title("Select Download Route")
                                            .pick_folder()
                                        {
                                            self.cfg.download_dir =
                                                picked.to_string_lossy().to_string();
                                            let _ = save_config(&self.cfg);
                                        }
                                    }
                                },
                            );
                        });
                    });

                ui.add_space(10.0);

                // URL Input Card (Rounded)
                egui::Frame::new()
                    .fill(BG_CARD)
                    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                    .corner_radius(CornerRadius::same(14))
                    .inner_margin(12.0)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("Media URLs")
                                    .size(13.0)
                                    .strong()
                                    .color(TEXT_PRIMARY),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let clear_btn = egui::Button::new(
                                        RichText::new("Clear").size(11.5).color(TEXT_MUTED),
                                    )
                                    .fill(BG_PILL)
                                    .corner_radius(CornerRadius::same(12));
                                    if ui.add(clear_btn).clicked() {
                                        self.url_input.clear();
                                        self.status_text = "Input cleared.".to_string();
                                        self.status_color = TEXT_MUTED;
                                    }

                                    let paste_btn = egui::Button::new(
                                        RichText::new("Paste").size(11.5).color(TEXT_PRIMARY),
                                    )
                                    .fill(BG_PILL)
                                    .corner_radius(CornerRadius::same(12));
                                    if ui.add(paste_btn).clicked() {
                                        self.paste_clipboard();
                                    }
                                },
                            );
                        });

                        ui.add_space(6.0);

                        egui::Frame::new()
                            .fill(BG_WELL)
                            .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                            .corner_radius(CornerRadius::same(10))
                            .inner_margin(8.0)
                            .show(ui, |ui| {
                                let text_edit = egui::TextEdit::multiline(&mut self.url_input)
                                    .desired_rows(3)
                                    .desired_width(f32::INFINITY)
                                    .frame(false)
                                    .hint_text(
                                        RichText::new(
                                            "Paste YouTube, SoundCloud, or Bandcamp link(s)...",
                                        )
                                        .color(TEXT_MUTED.linear_multiply(0.7)),
                                    )
                                    .font(FontId::monospace(12.5));
                                let resp = ui.add(text_edit);
                                if resp.has_focus()
                                    && ui.input(|i| {
                                        i.modifiers.ctrl && i.key_pressed(egui::Key::Enter)
                                    })
                                {
                                    self.start_download(ctx.clone());
                                }
                            });
                    });

                ui.add_space(10.0);

                // Segmented Format Pill + Primary Download Button
                ui.horizontal(|ui| {
                    // Segmented Pill
                    egui::Frame::new()
                        .fill(BG_WELL)
                        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(3.0)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let mp3_selected = self.format == MediaFormat::Mp3;
                                let mp3_btn = egui::Button::new(
                                    RichText::new("MP3 · Audio")
                                        .size(12.5)
                                        .strong()
                                        .color(if mp3_selected { TEXT_DARK } else { TEXT_MUTED }),
                                )
                                .fill(if mp3_selected {
                                    ACCENT
                                } else {
                                    Color32::TRANSPARENT
                                })
                                .stroke(Stroke::NONE)
                                .corner_radius(CornerRadius::same(7));
                                if ui.add(mp3_btn).clicked() {
                                    self.format = MediaFormat::Mp3;
                                }

                                let mp4_selected = self.format == MediaFormat::Mp4;
                                let mp4_btn = egui::Button::new(
                                    RichText::new("MP4 · Video")
                                        .size(12.5)
                                        .strong()
                                        .color(if mp4_selected { TEXT_DARK } else { TEXT_MUTED }),
                                )
                                .fill(if mp4_selected {
                                    ACCENT
                                } else {
                                    Color32::TRANSPARENT
                                })
                                .stroke(Stroke::NONE)
                                .corner_radius(CornerRadius::same(7));
                                if ui.add(mp4_btn).clicked() {
                                    self.format = MediaFormat::Mp4;
                                }
                            });
                        });

                    ui.add_space(6.0);
                    ui.checkbox(&mut self.auto_open_folder, "Auto-open");

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let busy = self.is_downloading || self.is_downloading_ytdlp;
                        let dl_label = if self.is_downloading {
                            "Downloading..."
                        } else {
                            "Download"
                        };
                        let dl_btn = egui::Button::new(
                            RichText::new(dl_label)
                                .size(13.5)
                                .strong()
                                .color(if busy { TEXT_MUTED } else { TEXT_DARK }),
                        )
                        .fill(if busy { BG_PILL } else { ACCENT })
                        .corner_radius(CornerRadius::same(10))
                        .min_size(Vec2::new(136.0, 34.0));

                        if ui.add_enabled(!busy, dl_btn).clicked() {
                            self.start_download(ctx.clone());
                        }
                    });
                });

                ui.add_space(10.0);

                // Status Bar with Dot
                ui.horizontal(|ui| {
                    ui.label(RichText::new("●").size(10.0).color(self.status_color));
                    ui.label(
                        RichText::new(&self.status_text)
                            .size(12.5)
                            .color(self.status_color),
                    );
                });

                ui.add_space(6.0);

                // Rounded Log Well
                egui::Frame::new()
                    .fill(BG_WELL)
                    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(10.0)
                    .show(ui, |ui| {
                        let avail = ui.available_size();
                        egui::ScrollArea::vertical()
                            .stick_to_bottom(true)
                            .max_height(avail.y.max(100.0))
                            .show(ui, |ui| {
                                ui.set_min_width(avail.x);
                                if self.logs.is_empty() {
                                    ui.label(
                                        RichText::new("Waiting for download...")
                                            .font(FontId::monospace(11.5))
                                            .color(TEXT_MUTED.linear_multiply(0.5)),
                                    );
                                } else {
                                    let log_text = self.logs.join("\n");
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(log_text)
                                                .font(FontId::monospace(11.5))
                                                .color(TEXT_MUTED),
                                        )
                                        .wrap(),
                                    );
                                }
                            });
                    });
            });
    }
}

fn sd_rounded_box(px: f32, py: f32, bx: f32, by: f32, r: f32) -> f32 {
    let dx = px.abs() - bx;
    let dy = py.abs() - by;
    (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt() + dx.max(dy).min(0.0) - r
}

fn create_app_icon() -> egui::IconData {
    const SIZE: usize = 64;
    let mut rgba = vec![0u8; SIZE * SIZE * 4];

    for y in 0..SIZE {
        for x in 0..SIZE {
            let fx = x as f32 + 0.5 - 32.0;
            let fy = y as f32 + 0.5 - 32.0;

            let bg_dist = sd_rounded_box(fx, fy, 18.0, 18.0, 10.0);
            if bg_dist > 0.5 {
                continue;
            }

            let alpha = ((0.5 - bg_dist).clamp(0.0, 1.0) * 255.0) as u8;
            let mut r: u8 = 0x17;
            let mut g: u8 = 0x17;
            let mut b: u8 = 0x1F;

            if bg_dist > -1.8 {
                r = 0x3A;
                g = 0x45;
                b = 0x6B;
            }

            let shaft_dist = sd_rounded_box(fx, fy + 7.0, 3.2, 8.5, 2.0);
            let head_dist = if fy >= -2.0 && fy <= 11.5 {
                let t = ((fy + 2.0) / 13.5).clamp(0.0, 1.0);
                let half_w = 12.5 * (1.0 - t);
                fx.abs() - half_w
            } else {
                10.0
            };

            if shaft_dist.min(head_dist) <= 0.4 {
                r = 0x7C;
                g = 0x9B;
                b = 0xFF;
            }

            if sd_rounded_box(fx, fy - 16.5, 13.0, 2.2, 2.0) <= 0.4 {
                r = 0xEC;
                g = 0xEE;
                b = 0xF4;
            }

            let idx = (y * SIZE + x) * 4;
            rgba[idx] = r;
            rgba[idx + 1] = g;
            rgba[idx + 2] = b;
            rgba[idx + 3] = alpha;
        }
    }

    egui::IconData {
        rgba,
        width: SIZE as u32,
        height: SIZE as u32,
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([640.0, 560.0])
            .with_min_inner_size([540.0, 460.0])
            .with_icon(create_app_icon()),
        ..Default::default()
    };

    eframe::run_native(
        "MP3 Downloader",
        options,
        Box::new(|cc| Ok(Box::new(Mp3DownloaderApp::new(cc)))),
    )
}
