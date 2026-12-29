use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, RichText, Stroke, Vec2};
use google_photos::{
    open_in_system_browser, scan_local_folder, ApprovalPopupData, GateStatus, GooglePhotosItem,
    InMemorySession, MediaKind, OAuthPkceConfig, PkceChallenge, SafeReplaceState,
};
use smartcompress_core::{
    analyze_video, detect_encoders, extract_metadata, start_compression_with_progress, CheckStatus,
    CompressionMode, CompressionOutcome, CompressionRequest, EncodingProgress, JobManager,
    MediaAnalysis, MetadataManifest, PreservationLevel, QualityProfile, SystemCapabilities,
};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::thread;

const GITHUB_REPO_URL: &str = "https://github.com/goutham-11-16/Smart-Compressor";

// Palette inspired directly by gelenmedya/rustyfiles (Windows 11 Fluent + Transparent Liquid Glass)
const fn premul(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    let r = ((r as u16 * a as u16) / 255) as u8;
    let g = ((g as u16 * a as u16) / 255) as u8;
    let b = ((b as u16 * a as u16) / 255) as u8;
    Color32::from_rgba_premultiplied(r, g, b, a)
}

const WINDOW_BG: Color32 = Color32::from_rgb(22, 24, 29);          // Mica dark glass base
const CONTENT_BG: Color32 = premul(16, 18, 22, 200);               // Transparent veil letting Mica glow through
const SIDEBAR_BG: Color32 = premul(24, 26, 32, 188);               // Frosted translucent left rail
const GLASS_TILE: Color32 = premul(255, 255, 255, 16);             // Fluent translucent CardFill
const GLASS_TILE_STRONG: Color32 = premul(24, 26, 32, 238);        // Elevated modal glass
const GLASS_HOVER: Color32 = premul(255, 255, 255, 26);            // Hover wash
const GLASS_BORDER: Color32 = premul(255, 255, 255, 30);           // Crisp glass hairline
const GLASS_SPECULAR: Color32 = premul(255, 255, 255, 62);         // Top-edge liquid glass highlight
const DIVIDER: Color32 = premul(255, 255, 255, 20);

const TEXT_PRIMARY: Color32 = Color32::from_rgb(242, 244, 248);
const TEXT_SECONDARY: Color32 = Color32::from_rgb(186, 192, 202);
const TEXT_TERTIARY: Color32 = Color32::from_rgb(132, 138, 148);

const ACCENT: Color32 = Color32::from_rgb(96, 205, 255);           // #60CDFF rustyfiles Sky Cyan
const ACCENT_INK: Color32 = Color32::from_rgb(10, 12, 16);
const EMERALD: Color32 = Color32::from_rgb(108, 203, 95);
const AMBER: Color32 = Color32::from_rgb(252, 225, 0);
const DANGER: Color32 = Color32::from_rgb(255, 153, 164);
const DANGER_BG: Color32 = premul(196, 43, 28, 46);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Screen {
    Dashboard,
    GooglePhotos,
    Processing,
    MetadataReport,
    History,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ThemeMode {
    DarkGlass,
    OledBlack,
}

enum WorkerEvent {
    Capabilities(Result<SystemCapabilities, String>),
    Analyzed(Result<(MediaAnalysis, MetadataManifest), String>),
    Progress(EncodingProgress),
    Compressed(Result<CompressionOutcome, String>),
    SafeReplaceResult(Result<SafeReplaceState, String>),
}

struct SmartCompressApp {
    screen: Screen,
    theme_mode: ThemeMode,

    // Streamlined Dashboard state
    input_path: String,
    output_path: String,
    selected_profile: QualityProfile,
    analysis: Option<MediaAnalysis>,
    manifest: Option<MetadataManifest>,
    is_analyzing: bool,

    // Real-time Processing state
    is_compressing: bool,
    current_job_name: Option<String>,
    live_progress: Option<EncodingProgress>,

    // Settings & Capabilities
    allow_hardware: bool,
    include_gps: bool,
    evaluate_quality: bool,
    capabilities: Option<SystemCapabilities>,

    // Complete reports & history
    reports: Vec<CompressionOutcome>,
    status_message: String,
    error_message: Option<String>,

    // Google Photos integrated session & hanging modal workflow
    oauth_client_id: String,
    oauth_auth_url: Option<String>,
    session: Option<InMemorySession>,
    photos_folder: String,
    photos_items: Vec<GooglePhotosItem>,
    pending_approval: Option<ApprovalPopupData>,
    safe_replace_state: Option<SafeReplaceState>,

    job_manager: Arc<JobManager>,
    tx: Sender<WorkerEvent>,
    rx: Receiver<WorkerEvent>,
}

impl SmartCompressApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        install_rustyfiles_fonts(&cc.egui_ctx);
        apply_fluent_glass_theme(&cc.egui_ctx, ThemeMode::DarkGlass);

        let (tx, rx) = channel();
        let tx_init = tx.clone();
        thread::spawn(move || {
            let res = detect_encoders().map_err(|e| e.to_string());
            let _ = tx_init.send(WorkerEvent::Capabilities(res));
        });

        let default_folder = "tests/sample-videos".to_string();
        let initial_items = scan_local_folder(&PathBuf::from(&default_folder)).unwrap_or_default();

        Self {
            screen: Screen::Dashboard,
            theme_mode: ThemeMode::DarkGlass,
            input_path: String::new(),
            output_path: String::new(),
            selected_profile: QualityProfile::Balanced,
            analysis: None,
            manifest: None,
            is_analyzing: false,
            is_compressing: false,
            current_job_name: None,
            live_progress: None,
            allow_hardware: true,
            include_gps: true,
            evaluate_quality: true,
            capabilities: None,
            reports: Vec::new(),
            status_message: "Pick a video to begin analysis.".to_string(),
            error_message: None,
            oauth_client_id: String::new(),
            oauth_auth_url: None,
            session: None,
            photos_folder: default_folder,
            photos_items: initial_items,
            pending_approval: None,
            safe_replace_state: None,
            job_manager: Arc::new(JobManager::new()),
            tx,
            rx,
        }
    }

    fn poll_events(&mut self) {
        while let Ok(ev) = self.rx.try_recv() {
            match ev {
                WorkerEvent::Capabilities(Ok(caps)) => {
                    self.capabilities = Some(caps);
                }
                WorkerEvent::Capabilities(Err(e)) => {
                    self.error_message = Some(format!("Encoder detection failed: {e}"));
                }
                WorkerEvent::Analyzed(Ok((a, m))) => {
                    self.is_analyzing = false;
                    self.error_message = None;
                    self.status_message = format!(
                        "Ready: {} ({}×{}, {}, {})",
                        a.file_name,
                        a.video.width,
                        a.video.height,
                        format_duration(a.duration_seconds),
                        a.video.codec_name
                    );
                    self.analysis = Some(a);
                    self.manifest = Some(m);
                }
                WorkerEvent::Analyzed(Err(e)) => {
                    self.is_analyzing = false;
                    self.error_message = Some(e);
                }
                WorkerEvent::Progress(p) => {
                    self.live_progress = Some(p);
                }
                WorkerEvent::Compressed(Ok(outcome)) => {
                    self.is_compressing = false;
                    self.live_progress = None;
                    self.error_message = None;
                    self.status_message = format!(
                        "Done! Saved {:.1}% — report added to Metadata Report & History.",
                        outcome.report.savings_percent
                    );
                    self.reports.insert(0, outcome);
                    self.screen = Screen::MetadataReport;
                }
                WorkerEvent::Compressed(Err(e)) => {
                    self.is_compressing = false;
                    self.live_progress = None;
                    if e.to_ascii_lowercase().contains("cancelled") {
                        self.error_message = None;
                        self.status_message = "Compression cancelled — original video untouched.".to_string();
                    } else {
                        self.error_message = Some(e);
                        self.status_message = "Compression failed — original video untouched.".to_string();
                    }
                }
                WorkerEvent::SafeReplaceResult(Ok(state)) => {
                    self.is_compressing = false;
                    self.live_progress = None;
                    self.error_message = None;
                    self.status_message = if state.ready_for_user_review() {
                        "Verified & playable! Review in Google Photos and delete the original manually if satisfied.".to_string()
                    } else {
                        "Workflow paused — original video untouched.".to_string()
                    };
                    if let Some(ref outcome) = state.outcome {
                        self.reports.insert(0, outcome.clone());
                    }
                    self.safe_replace_state = Some(state);
                }
                WorkerEvent::SafeReplaceResult(Err(e)) => {
                    self.is_compressing = false;
                    self.live_progress = None;
                    self.error_message = Some(e);
                    self.status_message = "Process stopped — original video untouched.".to_string();
                }
            }
        }
    }

    fn pick_input_video(&mut self) {
        let dialog = rfd::FileDialog::new()
            .set_title("Choose a Video to Analyze & Compress")
            .add_filter("Videos", &["mp4", "mov", "mkv", "webm", "m4v", "avi"]);
        if let Some(path) = dialog.pick_file() {
            self.set_input_and_analyze(path);
        }
    }

    fn set_input_and_analyze(&mut self, path: PathBuf) {
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("video");
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("mp4");
        let default_out = path
            .parent()
            .unwrap_or_else(|| std::path::Path::new("."))
            .join(format!("optimized_{stem}.{ext}"));

        self.input_path = path.display().to_string();
        self.output_path = default_out.display().to_string();
        self.analysis = None;
        self.manifest = None;
        self.is_analyzing = true;
        self.error_message = None;
        self.status_message = "Analyzing video & extracting metadata...".to_string();

        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = (|| -> Result<(MediaAnalysis, MetadataManifest), String> {
                let a = analyze_video(&path).map_err(|e| e.to_string())?;
                let m = extract_metadata(&path, PreservationLevel::Full).map_err(|e| e.to_string())?;
                Ok((a, m))
            })();
            let _ = tx.send(WorkerEvent::Analyzed(res));
        });
    }

    fn pick_output_location(&mut self) {
        let current = PathBuf::from(&self.output_path);
        let default_name = current
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("optimized_video.mp4");
        let dialog = rfd::FileDialog::new()
            .set_title("Choose Output Location (Never Overwrites Source)")
            .set_file_name(default_name)
            .add_filter("Video", &["mp4", "mov", "mkv"]);
        if let Some(path) = dialog.save_file() {
            self.output_path = path.display().to_string();
        }
    }

    fn trigger_compress(&mut self) {
        let input = PathBuf::from(self.input_path.trim());
        let output = PathBuf::from(self.output_path.trim());
        let name = input
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "video.mp4".to_string());

        let total_secs = self.analysis.as_ref().map(|a| a.duration_seconds).unwrap_or(0.0);
        let req = CompressionRequest {
            input_path: input,
            output_path: output,
            work_dir: None,
            mode: CompressionMode::Auto,
            profile: self.selected_profile,
            preservation_level: PreservationLevel::Full,
            include_gps: self.include_gps,
            allow_hardware_acceleration: self.allow_hardware,
            evaluate_quality: self.evaluate_quality,
            quality_sample_seconds: Some(5.0),
            manual: None,
        };

        let mgr = Arc::clone(&self.job_manager);
        let tx = self.tx.clone();
        self.is_compressing = true;
        self.current_job_name = Some(name);
        self.live_progress = Some(EncodingProgress {
            processed_seconds: 0.0,
            total_seconds: total_secs,
            percent: 0.0,
            eta_seconds: None,
            speed_x: None,
        });
        self.error_message = None;
        self.status_message = "Compressing video — live progress shown in Processing.".to_string();
        self.screen = Screen::Processing;

        thread::spawn(move || {
            let tx_prog = tx.clone();
            let mut cb = move |p: EncodingProgress| {
                let _ = tx_prog.send(WorkerEvent::Progress(p));
            };
            let res = start_compression_with_progress(&req, &mgr, Some(&mut cb))
                .map_err(|e| e.to_string());
            let _ = tx.send(WorkerEvent::Compressed(res));
        });
    }

    fn draw_sidebar(&mut self, ctx: &egui::Context) {
        let bg = if self.theme_mode == ThemeMode::OledBlack {
            Color32::BLACK
        } else {
            SIDEBAR_BG
        };
        egui::SidePanel::left("sidebar")
            .exact_width(236.0)
            .frame(egui::Frame::NONE.fill(bg).stroke(Stroke::new(1.0_f32, DIVIDER)).inner_margin(16))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(34.0), egui::Sense::hover());
                    ui.painter().rect_filled(rect, CornerRadius::same(10), ACCENT);
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "SC",
                        semibold_font(13.5),
                        ACCENT_INK,
                    );
                    ui.vertical(|ui| {
                        ui.label(RichText::new("SmartCompress").font(display_font(16.0)).color(TEXT_PRIMARY));
                        ui.horizontal(|ui| {
                            let (dot, _) = ui.allocate_exact_size(Vec2::splat(6.5), egui::Sense::hover());
                            ui.painter().circle_filled(dot.center(), 3.0_f32, EMERALD);
                            ui.label(RichText::new("Offline · Local").size(11.0).color(TEXT_SECONDARY));
                        });
                    });
                });

                ui.add_space(14.0);
                ui.add(egui::Separator::default().spacing(4.0));
                ui.add_space(10.0);

                // Simplified sidebar — exactly as requested
                self.nav_button(ui, Screen::Dashboard, "Dashboard", None);
                self.nav_button(ui, Screen::GooglePhotos, "Google Photos", None);
                self.nav_button(
                    ui,
                    Screen::Processing,
                    "Processing",
                    if self.is_compressing { Some("LIVE") } else { None },
                );
                self.nav_button(
                    ui,
                    Screen::MetadataReport,
                    "Metadata Report",
                    if !self.reports.is_empty() { Some("•") } else { None },
                );
                self.nav_button(ui, Screen::History, "History", None);
                ui.add_space(10.0);
                self.nav_button(ui, Screen::Settings, "Settings", None);
            });
    }

    fn nav_button(&mut self, ui: &mut egui::Ui, target: Screen, label: &str, badge: Option<&str>) {
        let active = self.screen == target;
        let desired = Vec2::new(ui.available_width(), 36.0);
        let (rect, resp) = ui.allocate_exact_size(desired, egui::Sense::click());

        let bg = if active {
            GLASS_HOVER
        } else if resp.hovered() {
            GLASS_TILE
        } else {
            Color32::TRANSPARENT
        };

        if bg != Color32::TRANSPARENT {
            ui.painter().rect_filled(rect, CornerRadius::same(9), bg);
            if active {
                let pill = egui::Rect::from_center_size(
                    egui::pos2(rect.left() + 3.5, rect.center().y),
                    Vec2::new(3.2, 16.0),
                );
                ui.painter().rect_filled(pill, CornerRadius::same(2), ACCENT);
            }
        }

        let ink = if active { TEXT_PRIMARY } else { TEXT_SECONDARY };
        ui.painter().text(
            egui::pos2(rect.left() + 16.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            label,
            if active { semibold_font(13.5) } else { FontId::proportional(13.5) },
            ink,
        );

        if let Some(b) = badge {
            ui.painter().text(
                egui::pos2(rect.right() - 12.0, rect.center().y),
                egui::Align2::RIGHT_CENTER,
                b,
                semibold_font(10.5),
                if b == "LIVE" { ACCENT } else { EMERALD },
            );
        }

        if resp.clicked() {
            self.screen = target;
        }
        ui.add_space(2.0);
    }

    fn draw_dashboard(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Make your videos smaller.").font(display_font(32.0)).color(TEXT_PRIMARY));
        ui.label(
            RichText::new("Pick a video -> inspect metadata -> choose a version -> pick output -> compress.")
                .size(14.0)
                .color(TEXT_SECONDARY),
        );
        ui.add_space(18.0);

        // Step 1: File Picker Card
        glass_card(ui, |ui| {
            ui.label(RichText::new("1. Choose Video").font(semibold_font(15.0)).color(TEXT_PRIMARY));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.add(fluent_primary_btn("File Picker")).clicked() {
                    self.pick_input_video();
                }
                if ui.add(fluent_secondary_btn("Load Sample 1080p")).clicked() {
                    let p = PathBuf::from("tests/sample-videos/sample_1080p_sdr.mp4");
                    if p.exists() {
                        self.set_input_and_analyze(p);
                    }
                }
                if self.is_analyzing {
                    ui.spinner();
                    ui.label(RichText::new("Analyzing...").color(ACCENT));
                }
            });
            if !self.input_path.is_empty() {
                ui.add_space(8.0);
                ui.label(RichText::new(format!("Selected: {}", self.input_path)).size(12.0).color(TEXT_TERTIARY));
            }
        });

        // Step 2: Metadata details (auto-shown once analyzed)
        if let Some(a) = &self.analysis {
            ui.add_space(14.0);
            glass_card(ui, |ui| {
                ui.label(RichText::new("2. Video & Metadata Details").font(semibold_font(15.0)).color(TEXT_PRIMARY));
                ui.add_space(8.0);
                egui::Grid::new("dash_meta_grid")
                    .spacing([28.0, 6.0])
                    .show(ui, |ui| {
                        kv_pair(ui, "File", &a.file_name);
                        kv_pair(ui, "Original Size", &format!("{:.2} MB", a.file_size_bytes as f64 / 1_048_576.0));
                        ui.end_row();
                        kv_pair(ui, "Resolution", &format!("{} × {} ({:.2} fps)", a.video.width, a.video.height, a.video.frame_rate));
                        kv_pair(ui, "Duration", &format_duration(a.duration_seconds));
                        ui.end_row();
                        kv_pair(ui, "Codec", &format!("{} · {:.2} Mbps", a.video.codec_name, a.overall_bitrate_bps as f64 / 1_000_000.0));
                        kv_pair(ui, "HDR", if a.video.is_hdr { "Yes (10-bit HDR preserved)" } else { "No (SDR)" });
                        ui.end_row();
                        if let Some(m) = &self.manifest {
                            kv_pair(
                                ui,
                                "Recording Date",
                                m.timestamps.best_recording_timestamp().unwrap_or("Not present"),
                            );
                            let gps_text = m
                                .gps
                                .as_ref()
                                .map(|g| format!("{:.4}, {:.4}", g.latitude, g.longitude))
                                .unwrap_or_else(|| "Not present".to_string());
                            kv_pair(ui, "GPS", &gps_text);
                            ui.end_row();
                        }
                    });
            });

            // Step 3: Choose Compression Version
            ui.add_space(14.0);
            let orig_mb = a.file_size_bytes as f64 / 1_048_576.0;
            glass_card(ui, |ui| {
                ui.label(RichText::new("3. Choose Version").font(semibold_font(15.0)).color(TEXT_PRIMARY));
                ui.add_space(8.0);
                for (profile, title, desc, factor) in [
                    (QualityProfile::MaxQuality, "Maximum Quality", "VMAF 97+ · Near-lossless detail", 0.68_f64),
                    (QualityProfile::Balanced, "Balanced (Recommended)", "VMAF 95+ · Best quality & size", 0.50_f64),
                    (QualityProfile::MaxSavings, "Maximum Savings", "Smallest file · AV1 preferred", 0.34_f64),
                ] {
                    let selected = self.selected_profile == profile;
                    let fill = if selected { premul(96, 205, 255, 32) } else { GLASS_TILE };
                    let stroke = if selected { Stroke::new(1.2_f32, ACCENT) } else { Stroke::new(1.0_f32, GLASS_BORDER) };
                    let resp = egui::Frame::NONE
                        .fill(fill)
                        .stroke(stroke)
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(12)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.radio_value(
                                    &mut self.selected_profile,
                                    profile,
                                    RichText::new(title).font(semibold_font(13.5)).color(TEXT_PRIMARY),
                                );
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "~{:.2} MB (save ~{:.0}%)",
                                            orig_mb * factor,
                                            (1.0 - factor) * 100.0
                                        ))
                                        .font(semibold_font(12.5))
                                        .color(EMERALD),
                                    );
                                });
                            });
                            ui.label(RichText::new(format!("    {desc}")).size(11.5).color(TEXT_SECONDARY));
                        })
                        .response;
                    if resp.interact(egui::Sense::click()).clicked() {
                        self.selected_profile = profile;
                    }
                    ui.add_space(6.0);
                }
            });

            // Step 4: Output Location & Start
            ui.add_space(14.0);
            glass_card(ui, |ui| {
                ui.label(RichText::new("4. Output Location & Start").font(semibold_font(15.0)).color(TEXT_PRIMARY));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.output_path).desired_width(480.0).margin(Vec2::new(10.0, 7.0)));
                    if ui.add(fluent_secondary_btn("Choose Output...")).clicked() {
                        self.pick_output_location();
                    }
                });
                ui.add_space(12.0);
                if ui.add_enabled(!self.is_compressing, fluent_primary_btn("Start Compression")).clicked() {
                    self.trigger_compress();
                }
            });
        }
    }

    fn draw_processing(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Processing").font(display_font(28.0)).color(TEXT_PRIMARY));
        ui.add_space(14.0);

        if self.is_compressing {
            let name = self.current_job_name.as_deref().unwrap_or("video").to_string();
            let mut cancel_clicked = false;
            glass_card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new(format!("Compressing {name}")).font(semibold_font(16.0)).color(TEXT_PRIMARY));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let cancel_btn = egui::Button::new(
                            RichText::new("Cancel").font(semibold_font(13.0)).color(Color32::WHITE),
                        )
                        .fill(Color32::from_rgb(196, 43, 28))
                        .corner_radius(CornerRadius::same(8))
                        .min_size(Vec2::new(96.0, 32.0));
                        if ui.add(cancel_btn).clicked() {
                            cancel_clicked = true;
                        }
                    });
                });
                ui.add_space(12.0);

                if let Some(p) = &self.live_progress {
                    let frac = (p.percent / 100.0).clamp(0.0, 1.0) as f32;
                    ui.add(egui::ProgressBar::new(frac).show_percentage().animate(true));
                    ui.add_space(12.0);
                    egui::Grid::new("live_progress_stats").spacing([30.0, 6.0]).show(ui, |ui| {
                        kv_pair(ui, "Progress", &format!("{:.1}%", p.percent));
                        kv_pair(
                            ui,
                            "ETA",
                            &p.eta_seconds.map(format_duration).unwrap_or_else(|| "Calculating...".to_string()),
                        );
                        ui.end_row();
                        kv_pair(ui, "Completed", &format_duration(p.processed_seconds));
                        kv_pair(ui, "Total Duration", &format_duration(p.total_seconds));
                        ui.end_row();
                        if let Some(sp) = p.speed_x {
                            kv_pair(ui, "Speed", &format!("{sp:.2}×"));
                            ui.end_row();
                        }
                    });
                } else {
                    ui.label(RichText::new("Preparing encoder & restoring metadata...").color(TEXT_SECONDARY));
                }
            });

            if cancel_clicked {
                self.job_manager.cancel_all();
                self.is_compressing = false;
                self.live_progress = None;
                self.status_message = "Compression cancelled — original video untouched.".to_string();
            }
        } else {
            glass_card(ui, |ui| {
                ui.label(RichText::new("No active compression job.").font(semibold_font(14.5)).color(TEXT_PRIMARY));
                ui.label(RichText::new("Pick a video on the Dashboard and click Start Compression — live progress, ETA, duration, and Cancel appear here.").color(TEXT_SECONDARY));
            });
        }
    }

    fn draw_metadata_report(&self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Metadata Report").font(display_font(28.0)).color(TEXT_PRIMARY));
        ui.label(RichText::new("Complete comparison & metadata verification for every compressed video.").color(TEXT_SECONDARY));
        ui.add_space(14.0);

        if self.reports.is_empty() {
            glass_card(ui, |ui| {
                ui.label(RichText::new("No reports yet. Compress a video to see full before/after metadata comparisons here.").color(TEXT_SECONDARY));
            });
            return;
        }

        for out in &self.reports {
            let r = &out.report;
            glass_card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&r.output_file).font(semibold_font(15.0)).color(TEXT_PRIMARY));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let (label, color) = if r.passed { ("PASSED", EMERALD) } else { ("CHECK WARNINGS", AMBER) };
                        ui.label(RichText::new(label).font(semibold_font(12.0)).color(color));
                    });
                });
                ui.add_space(6.0);
                ui.label(
                    RichText::new(format!(
                        "{:.2} MB  ->  {:.2} MB  (saved {:.1}%)  ·  Encoder: {}  ·  Time: {:.1}s",
                        r.source_size_bytes as f64 / 1_048_576.0,
                        r.output_size_bytes as f64 / 1_048_576.0,
                        r.savings_percent,
                        out.strategy.encoder_name,
                        r.encoding_time_ms as f64 / 1000.0
                    ))
                    .size(12.5)
                    .color(ACCENT),
                );
                if let Some(q) = &r.quality_metric {
                    ui.label(RichText::new(format!("Quality: {}", q.summary)).size(12.0).color(EMERALD));
                }
                ui.add_space(10.0);

                egui::Grid::new(format!("meta_grid_{}", r.job_id))
                    .striped(true)
                    .spacing([20.0, 6.0])
                    .show(ui, |ui| {
                        ui.label(RichText::new("FIELD").font(semibold_font(11.5)).color(TEXT_TERTIARY));
                        ui.label(RichText::new("ORIGINAL").font(semibold_font(11.5)).color(TEXT_TERTIARY));
                        ui.label(RichText::new("OUTPUT").font(semibold_font(11.5)).color(TEXT_TERTIARY));
                        ui.label(RichText::new("STATUS").font(semibold_font(11.5)).color(TEXT_TERTIARY));
                        ui.end_row();
                        for c in &r.checks {
                            let color = match c.status {
                                CheckStatus::Preserved => EMERALD,
                                CheckStatus::Warning | CheckStatus::Modified => AMBER,
                                CheckStatus::Missing | CheckStatus::Failed => DANGER,
                            };
                            ui.label(RichText::new(&c.field).font(semibold_font(12.5)).color(TEXT_PRIMARY));
                            ui.label(c.expected.as_deref().unwrap_or("—"));
                            ui.label(c.actual.as_deref().unwrap_or("—"));
                            ui.label(RichText::new(format!("{:?}", c.status)).font(semibold_font(12.0)).color(color));
                            ui.end_row();
                        }
                    });
            });
            ui.add_space(12.0);
        }
    }

    fn draw_history(&self, ui: &mut egui::Ui) {
        ui.label(RichText::new("History").font(display_font(28.0)).color(TEXT_PRIMARY));
        ui.add_space(14.0);
        if self.reports.is_empty() {
            glass_card(ui, |ui| {
                ui.label(RichText::new("No completed jobs in this session yet.").color(TEXT_SECONDARY));
            });
        } else {
            for item in &self.reports {
                glass_card(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&item.output_video_path).font(semibold_font(14.0)).color(TEXT_PRIMARY));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                RichText::new(format!("Saved {:.1}%", item.report.savings_percent))
                                    .font(semibold_font(12.5))
                                    .color(EMERALD),
                            );
                        });
                    });
                    ui.label(
                        RichText::new(format!(
                            "{}  ·  {}  ·  Manifest: {}",
                            item.job_id, item.strategy.encoder_name, item.metadata_manifest_path
                        ))
                        .size(11.5)
                        .color(TEXT_TERTIARY),
                    );
                });
                ui.add_space(8.0);
            }
        }
    }

    fn draw_settings(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        ui.label(RichText::new("Settings").font(display_font(28.0)).color(TEXT_PRIMARY));
        ui.add_space(14.0);

        glass_card(ui, |ui| {
            ui.label(RichText::new("Appearance (rustyfiles glass)").font(semibold_font(15.0)).color(TEXT_PRIMARY));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.radio_value(&mut self.theme_mode, ThemeMode::DarkGlass, "Transparent Dark Glass").changed() {
                    apply_fluent_glass_theme(ctx, self.theme_mode);
                }
                if ui.radio_value(&mut self.theme_mode, ThemeMode::OledBlack, "OLED Pure Black").changed() {
                    apply_fluent_glass_theme(ctx, self.theme_mode);
                }
            });
            ui.add_space(10.0);
            ui.checkbox(&mut self.allow_hardware, "Use hardware acceleration when available");
            ui.checkbox(&mut self.include_gps, "Preserve GPS location coordinates");
            ui.checkbox(&mut self.evaluate_quality, "Run quality score check (VMAF / SSIM fallback)");
        });

        ui.add_space(14.0);

        glass_card(ui, |ui| {
            ui.label(RichText::new("Privacy & Security").font(semibold_font(15.0)).color(EMERALD));
            ui.add_space(6.0);
            ui.label(RichText::new("• 100% local & offline video processing — no mandatory cloud uploads.").color(TEXT_SECONDARY));
            ui.label(RichText::new("• Zero passwords stored, read, or transmitted by SmartCompress.").color(TEXT_SECONDARY));
            ui.label(RichText::new("• Google Photos sign-in uses an isolated embedded browser profile stored only on your device.").color(TEXT_SECONDARY));
            ui.label(RichText::new("• Original video files are NEVER overwritten or automatically deleted.").color(TEXT_SECONDARY));
        });

        ui.add_space(14.0);

        glass_card(ui, |ui| {
            ui.label(RichText::new("GitHub & Source Code").font(semibold_font(15.0)).color(TEXT_PRIMARY));
            ui.add_space(6.0);
            ui.label(RichText::new(GITHUB_REPO_URL).color(ACCENT));
            ui.add_space(8.0);
            if ui.add(fluent_secondary_btn("Open GitHub Repo")).clicked() {
                let _ = open_in_system_browser(GITHUB_REPO_URL);
            }
            if let Some(caps) = &self.capabilities {
                ui.add_space(10.0);
                ui.separator();
                ui.label(
                    RichText::new(format!(
                        "System: {} ({}) · Encoders: {}",
                        caps.platform,
                        caps.arch,
                        caps.encoders.iter().map(|e| e.name.as_str()).collect::<Vec<_>>().join(", ")
                    ))
                    .size(11.5)
                    .color(TEXT_TERTIARY),
                );
            }
        });
    }

    fn draw_google_photos(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Google Photos").font(display_font(28.0)).color(TEXT_PRIMARY));
        ui.label(
            RichText::new("Opens in SmartCompress's isolated browser session (stays logged in like BitChord). Opening a video pops up the quality & approval modal.")
                .color(TEXT_SECONDARY),
        );
        ui.add_space(14.0);

        glass_card(ui, |ui| {
            ui.label(RichText::new("Isolated Browser Session").font(semibold_font(15.0)).color(TEXT_PRIMARY));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.add(fluent_primary_btn("Sign In & Open Google Photos")).clicked() {
                    match launch_embedded_browser("login") {
                        Ok(()) => {
                            self.error_message = None;
                            self.status_message =
                                "Opened Google Photos inside SmartCompress embedded browser (isolated session)."
                                    .to_string();
                        }
                        Err(e) => self.error_message = Some(format!("Could not open embedded browser: {e}")),
                    }
                }
                if ui.add(fluent_secondary_btn("Open Library")).clicked() {
                    if let Err(e) = launch_embedded_browser("library") {
                        self.error_message = Some(format!("Could not open embedded browser: {e}"));
                    }
                }
                if ui.add(fluent_secondary_btn("Clear Session")).clicked() {
                    let _ = smartcompress_browser::run("clear");
                    if let Some(mut s) = self.session.take() {
                        s.wipe();
                    }
                    self.oauth_auth_url = None;
                    self.status_message = "Isolated browser session wiped.".to_string();
                }
            });

            ui.add_space(8.0);
            ui.collapsing("Optional: OAuth 2.0 PKCE Link", |ui| {
                ui.add(egui::TextEdit::singleline(&mut self.oauth_client_id).hint_text("xxxx.apps.googleusercontent.com").desired_width(f32::INFINITY));
                ui.add_space(6.0);
                if ui.add(fluent_secondary_btn("Generate PKCE Link")).clicked() {
                    match OAuthPkceConfig::for_desktop(self.oauth_client_id.clone(), 53123) {
                        Ok(cfg) => {
                            let pkce = PkceChallenge::generate();
                            self.oauth_auth_url = Some(pkce.build_auth_url(&cfg));
                        }
                        Err(e) => self.error_message = Some(e.to_string()),
                    }
                }
                if let Some(url) = &self.oauth_auth_url {
                    ui.add(egui::TextEdit::singleline(&mut url.clone()).desired_width(f32::INFINITY));
                }
            });
        });

        ui.add_space(14.0);

        glass_card(ui, |ui| {
            ui.label(RichText::new("Synced / Takeout Videos").font(semibold_font(15.0)).color(TEXT_PRIMARY));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.photos_folder).desired_width(420.0).margin(Vec2::new(10.0, 7.0)));
                if ui.add(fluent_secondary_btn("Refresh")).clicked() {
                    if let Ok(items) = scan_local_folder(&PathBuf::from(self.photos_folder.trim())) {
                        self.photos_items = items;
                    }
                }
            });
            ui.add_space(10.0);

            let mut clicked: Option<GooglePhotosItem> = None;
            for item in &self.photos_items {
                egui::Frame::NONE
                    .fill(GLASS_TILE)
                    .stroke(Stroke::new(1.0_f32, GLASS_BORDER))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(12)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(if item.kind == MediaKind::Video { "VIDEO" } else { "PHOTO" }).font(semibold_font(10.5)).color(ACCENT));
                            ui.label(RichText::new(&item.filename).font(semibold_font(13.5)).color(TEXT_PRIMARY));
                            ui.label(RichText::new(format!("{:.2} MB", item.size_bytes as f64 / 1_048_576.0)).color(TEXT_TERTIARY));
                            if item.is_hdr {
                                ui.label(RichText::new("HDR").font(semibold_font(10.5)).color(AMBER));
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.add(fluent_primary_btn("Open Video")).clicked() {
                                    clicked = Some(item.clone());
                                }
                            });
                        });
                    });
                ui.add_space(6.0);
            }
            if let Some(item) = clicked {
                self.safe_replace_state = None;
                self.pending_approval = Some(ApprovalPopupData::build_for_item(
                    item,
                    self.selected_profile,
                    self.allow_hardware,
                ));
            }
        });

        if let Some(state) = &mut self.safe_replace_state {
            ui.add_space(14.0);
            glass_card(ui, |ui| {
                ui.label(RichText::new(format!("Safe Process — {}", state.item_name)).font(semibold_font(15.0)).color(TEXT_PRIMARY));
                ui.add_space(8.0);
                gate_row(ui, "1. Download / Stage Locally", state.download_status, None);
                gate_row(ui, "2. Compress (Keep Date, GPS, HDR)", state.compress_status, None);
                gate_row(ui, "3. Upload / Stage for Google Photos", state.upload_status, state.upload_note.as_deref());
                gate_row(
                    ui,
                    "4. Refresh & Verify Playable",
                    state.refresh_verify_status,
                    state.metadata_summary.as_deref().or(state.playback_note.as_deref()),
                );
                if state.ready_for_user_review() {
                    ui.add_space(8.0);
                    ui.label(RichText::new("Ready for your review! Delete the original manually in Google Photos if satisfied — SmartCompress never deletes originals.").color(EMERALD));
                }
            });
        }
    }

    fn draw_approval_modal(&mut self, ctx: &egui::Context) {
        let Some(mut popup) = self.pending_approval.take() else {
            return;
        };
        let mut close_modal = false;
        let mut start_workflow = false;

        egui::Window::new("Compress this video? — Choose Quality")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .fixed_size([540.0, 430.0])
            .frame(
                egui::Frame::NONE
                    .fill(GLASS_TILE_STRONG)
                    .stroke(Stroke::new(1.2_f32, ACCENT))
                    .corner_radius(CornerRadius::same(14))
                    .inner_margin(20),
            )
            .show(ctx, |ui| {
                ui.label(RichText::new(&popup.item.filename).font(display_font(20.0)).color(TEXT_PRIMARY));
                ui.add_space(6.0);
                kv_pair(ui, "Original", &format!("{:.2} MB", popup.item.size_bytes as f64 / 1_048_576.0));
                if let (Some(w), Some(h)) = (popup.item.width, popup.item.height) {
                    kv_pair(ui, "Resolution", &format!("{w} × {h}"));
                }
                ui.add_space(8.0);

                let tiers = popup.tier_estimates.clone();
                let mut picked = popup.selected_profile;
                for tier in tiers {
                    let selected = picked == tier.profile;
                    let fill = if selected { premul(96, 205, 255, 32) } else { GLASS_TILE };
                    let stroke = if selected { Stroke::new(1.2_f32, ACCENT) } else { Stroke::new(1.0_f32, GLASS_BORDER) };
                    let resp = egui::Frame::NONE
                        .fill(fill)
                        .stroke(stroke)
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(10)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.radio_value(&mut picked, tier.profile, RichText::new(&tier.label).font(semibold_font(13.0)).color(TEXT_PRIMARY));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.label(
                                        RichText::new(format!("~{:.2} MB (save ~{:.0}%)", tier.estimated_bytes as f64 / 1_048_576.0, tier.savings_percent))
                                            .font(semibold_font(12.5))
                                            .color(EMERALD),
                                    );
                                });
                            });
                            ui.label(RichText::new(format!("    {}", tier.description)).size(11.5).color(TEXT_SECONDARY));
                        })
                        .response;
                    if resp.interact(egui::Sense::click()).clicked() {
                        picked = tier.profile;
                    }
                    ui.add_space(5.0);
                }
                if picked != popup.selected_profile {
                    popup.select_profile(picked);
                }
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui.add(fluent_primary_btn("Approve & Start")).clicked() {
                        popup.user_approved = true;
                        start_workflow = true;
                        close_modal = true;
                    }
                    if ui.add(fluent_secondary_btn("Cancel")).clicked() {
                        close_modal = true;
                    }
                });
            });

        if start_workflow && popup.ensure_approved().is_ok() {
            if let Some(src) = popup.item.local_path {
                if popup.item.kind == MediaKind::Video {
                    self.selected_profile = popup.selected_profile;
                    let name = src.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "video.mp4".into());
                    let stem = src.file_stem().and_then(|s| s.to_str()).unwrap_or("video");
                    let ext = src.extension().and_then(|e| e.to_str()).unwrap_or("mp4");
                    let out = src.parent().unwrap_or_else(|| std::path::Path::new(".")).join(format!("optimized_{stem}.{ext}"));
                    let profile = popup.selected_profile;
                    let hw = self.allow_hardware;
                    let eval_q = self.evaluate_quality;
                    let tx = self.tx.clone();
                    self.is_compressing = true;
                    self.safe_replace_state = Some(SafeReplaceState::new(name.clone(), src.clone(), profile));
                    thread::spawn(move || {
                        let mut state = SafeReplaceState::new(name, src, profile);
                        let work_dir = out.parent().unwrap_or_else(|| std::path::Path::new(".")).to_path_buf();
                        let res = (|| -> Result<SafeReplaceState, google_photos::SafetyError> {
                            state.step_download_or_stage(&work_dir)?;
                            state.step_compress(&out, hw, eval_q)?;
                            state.step_upload_or_stage()?;
                            state.step_refresh_and_verify_playable()?;
                            Ok(state)
                        })();
                        let _ = tx.send(WorkerEvent::SafeReplaceResult(res.map_err(|e| e.to_string())));
                    });
                }
            }
        } else if !close_modal {
            self.pending_approval = Some(popup);
        }
    }
}

impl eframe::App for SmartCompressApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_events();
        if self.is_analyzing || self.is_compressing || self.capabilities.is_none() {
            ctx.request_repaint_after(std::time::Duration::from_millis(80));
        }

        // Ambient rustyfiles-style Mica glass glow behind translucent panels
        let r = ctx.screen_rect();
        if self.theme_mode == ThemeMode::DarkGlass {
            let bg = ctx.layer_painter(egui::LayerId::background());
            bg.rect_filled(r, CornerRadius::ZERO, WINDOW_BG);
            bg.circle_filled(egui::pos2(r.right() - 100.0, 40.0), 340.0, premul(96, 205, 255, 28));
            bg.circle_filled(egui::pos2(160.0, r.bottom() - 40.0), 300.0, premul(108, 203, 95, 18));
        }

        self.draw_sidebar(ctx);

        let content_bg = if self.theme_mode == ThemeMode::OledBlack {
            Color32::BLACK
        } else {
            CONTENT_BG
        };

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(content_bg).inner_margin(28))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    if let Some(err) = &self.error_message {
                        egui::Frame::NONE
                            .fill(DANGER_BG)
                            .stroke(Stroke::new(1.0_f32, DANGER))
                            .corner_radius(CornerRadius::same(10))
                            .inner_margin(12)
                            .show(ui, |ui| {
                                ui.label(RichText::new(err).color(DANGER));
                            });
                        ui.add_space(12.0);
                    }

                    match self.screen {
                        Screen::Dashboard => self.draw_dashboard(ui),
                        Screen::GooglePhotos => self.draw_google_photos(ui),
                        Screen::Processing => self.draw_processing(ui),
                        Screen::MetadataReport => self.draw_metadata_report(ui),
                        Screen::History => self.draw_history(ui),
                        Screen::Settings => self.draw_settings(ctx, ui),
                    }

                    ui.add_space(18.0);
                    ui.label(RichText::new(&self.status_message).size(12.0).color(TEXT_TERTIARY));
                });
            });

        self.draw_approval_modal(ctx);
    }
}

fn gate_row(ui: &mut egui::Ui, label: &str, status: GateStatus, note: Option<&str>) {
    let (badge, color) = match status {
        GateStatus::Pending => ("PENDING", TEXT_TERTIARY),
        GateStatus::InProgress => ("RUNNING", ACCENT),
        GateStatus::Passed => ("PASSED", EMERALD),
        GateStatus::Failed => ("FAILED", DANGER),
    };
    ui.horizontal(|ui| {
        ui.label(RichText::new(badge).font(semibold_font(11.0)).color(color));
        ui.label(RichText::new(label).color(TEXT_PRIMARY));
    });
    if let Some(n) = note {
        ui.label(RichText::new(format!("    {n}")).size(11.5).color(TEXT_SECONDARY));
    }
    ui.add_space(4.0);
}

fn glass_card(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui)) {
    let resp = egui::Frame::NONE
        .fill(GLASS_TILE)
        .stroke(Stroke::new(1.0_f32, GLASS_BORDER))
        .corner_radius(CornerRadius::same(13))
        .inner_margin(18)
        .show(ui, add_contents);

    let r = resp.response.rect;
    ui.painter().line_segment(
        [egui::pos2(r.left() + 14.0, r.top() + 0.5), egui::pos2(r.right() - 14.0, r.top() + 0.5)],
        Stroke::new(1.0_f32, GLASS_SPECULAR),
    );
}

fn fluent_primary_btn(label: &str) -> egui::Button<'_> {
    egui::Button::new(RichText::new(label).font(semibold_font(13.0)).color(ACCENT_INK))
        .fill(ACCENT)
        .corner_radius(CornerRadius::same(8))
        .min_size(Vec2::new(128.0, 34.0))
}

fn fluent_secondary_btn(label: &str) -> egui::Button<'_> {
    egui::Button::new(RichText::new(label).font(semibold_font(13.0)).color(TEXT_PRIMARY))
        .fill(GLASS_TILE)
        .stroke(Stroke::new(1.0_f32, GLASS_BORDER))
        .corner_radius(CornerRadius::same(8))
        .min_size(Vec2::new(128.0, 34.0))
}

fn kv_pair(ui: &mut egui::Ui, key: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("{key}:")).font(semibold_font(12.5)).color(TEXT_TERTIARY));
        ui.label(RichText::new(value).color(TEXT_PRIMARY));
    });
}

fn format_duration(seconds: f64) -> String {
    let secs = seconds.max(0.0).round() as u64;
    let m = secs / 60;
    let s = secs % 60;
    if m >= 60 {
        format!("{}h {:02}m {:02}s", m / 60, m % 60, s)
    } else {
        format!("{m}:{s:02} min")
    }
}

fn display_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("display".into()))
}

fn semibold_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

fn install_rustyfiles_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        "inal_regular".to_owned(),
        FontData::from_static(include_bytes!("../assets/fonts/InalSans-Regular.ttf")).into(),
    );
    fonts.font_data.insert(
        "inal_semibold".to_owned(),
        FontData::from_static(include_bytes!("../assets/fonts/InalSans-SemiBold.ttf")).into(),
    );
    fonts.font_data.insert(
        "bricolage_semibold".to_owned(),
        FontData::from_static(include_bytes!("../assets/fonts/BricolageGrotesque-SemiBold.otf")).into(),
    );
    fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "inal_regular".to_owned());
    fonts.families.insert(FontFamily::Name("semibold".into()), vec!["inal_semibold".to_owned()]);
    fonts.families.insert(FontFamily::Name("display".into()), vec!["bricolage_semibold".to_owned(), "inal_semibold".to_owned()]);
    ctx.set_fonts(fonts);
}

fn apply_fluent_glass_theme(ctx: &egui::Context, mode: ThemeMode) {
    let mut visuals = egui::Visuals::dark();
    visuals.window_fill = if mode == ThemeMode::OledBlack { Color32::BLACK } else { WINDOW_BG };
    visuals.panel_fill = if mode == ThemeMode::OledBlack { Color32::BLACK } else { CONTENT_BG };
    visuals.override_text_color = Some(TEXT_PRIMARY);
    visuals.widgets.noninteractive.bg_fill = GLASS_TILE;
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.inactive.bg_fill = premul(255, 255, 255, 18);
    visuals.widgets.hovered.bg_fill = GLASS_HOVER;
    visuals.widgets.active.bg_fill = premul(255, 255, 255, 30);
    visuals.selection.bg_fill = ACCENT;
    visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT_INK);
    ctx.set_visuals(visuals);
}

fn launch_embedded_browser(mode: &str) -> std::io::Result<()> {
    let exe = std::env::current_exe()?;
    std::process::Command::new(exe)
        .args(["--browser", mode])
        .spawn()?;
    Ok(())
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--browser") {
        let mode = args.get(2).map(String::as_str).unwrap_or("login");
        smartcompress_browser::run(mode).expect("failed to launch embedded Google Photos browser");
        return Ok(());
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("SmartCompress")
            .with_inner_size([1120.0, 740.0])
            .with_min_inner_size([820.0, 540.0]),
        ..Default::default()
    };
    eframe::run_native(
        "SmartCompress",
        options,
        Box::new(|cc| Ok(Box::new(SmartCompressApp::new(cc)))),
    )
}
