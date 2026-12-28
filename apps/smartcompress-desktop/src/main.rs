use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, RichText, Stroke, Vec2};
use google_photos::{
    scan_local_folder, ApprovalPopupData, GateStatus, GooglePhotosItem, InMemorySession, MediaKind,
    OAuthPkceConfig, PkceChallenge, SafeReplaceState,
};
use smartcompress_core::{
    analyze_video, detect_encoders, estimate_compression, start_compression, CheckStatus,
    CodecFamily, CompressionEstimate, CompressionMode, CompressionOutcome, CompressionRequest,
    JobManager, ManualOptions, MediaAnalysis, PreservationLevel, QualityProfile,
    SystemCapabilities,
};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::thread;

// Palette inspired directly by gelenmedya/rustyfiles (Windows 11 Fluent + Liquid Glass + SwiftUI softness)
const fn premul(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    let r = ((r as u16 * a as u16) / 255) as u8;
    let g = ((g as u16 * a as u16) / 255) as u8;
    let b = ((b as u16 * a as u16) / 255) as u8;
    Color32::from_rgba_premultiplied(r, g, b, a)
}

const WINDOW_BG: Color32 = Color32::from_rgb(28, 28, 30);          // #1C1C1E Mica base
const CONTENT_BG: Color32 = premul(20, 20, 22, 232);               // #141416 calm translucent veil
const SIDEBAR_BG: Color32 = premul(26, 26, 29, 224);               // frosted left rail
const GLASS_TILE: Color32 = premul(255, 255, 255, 13);             // ~5.1% Fluent CardFill
const GLASS_TILE_STRONG: Color32 = premul(26, 28, 32, 246);        // elevated modal glass
const GLASS_HOVER: Color32 = premul(255, 255, 255, 22);            // ~8.6% hover fill
const GLASS_BORDER: Color32 = premul(255, 255, 255, 24);           // ~9.4% hairline
const GLASS_SPECULAR: Color32 = premul(255, 255, 255, 42);         // subtle top glass sheen
const DIVIDER: Color32 = premul(255, 255, 255, 18);

const TEXT_PRIMARY: Color32 = Color32::from_rgb(240, 240, 242);    // ~94% white
const TEXT_SECONDARY: Color32 = Color32::from_rgb(184, 188, 196);  // ~70% white
const TEXT_TERTIARY: Color32 = Color32::from_rgb(128, 132, 140);   // ~46% white

const ACCENT: Color32 = Color32::from_rgb(96, 205, 255);           // #60CDFF rustyfiles Fluent Sky Cyan
const ACCENT_INK: Color32 = Color32::from_rgb(12, 14, 18);         // dark text on light accent (Fluent rule)
const EMERALD: Color32 = Color32::from_rgb(108, 203, 95);          // Fluent green
const AMBER: Color32 = Color32::from_rgb(252, 225, 0);             // Fluent amber/gold
const DANGER: Color32 = Color32::from_rgb(255, 153, 164);          // Fluent soft danger ink
const DANGER_BG: Color32 = premul(196, 43, 28, 42);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Screen {
    Dashboard,
    GooglePhotos,
    SafeReplace,
    Details,
    Auto,
    Manual,
    Processing,
    Comparison,
    Metadata,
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
    Analysis(Result<MediaAnalysis, String>),
    Estimate(Result<CompressionEstimate, String>),
    Compressed(Result<CompressionOutcome, String>),
    SafeReplaceResult(Result<SafeReplaceState, String>),
}

struct SmartCompressApp {
    screen: Screen,
    theme_mode: ThemeMode,
    input_path: String,
    output_path: String,
    mode: CompressionMode,
    profile: QualityProfile,
    manual_codec: CodecFamily,
    manual_crf: u8,
    allow_hardware: bool,
    include_gps: bool,
    evaluate_quality: bool,
    preservation_level: PreservationLevel,

    capabilities: Option<SystemCapabilities>,
    analysis: Option<MediaAnalysis>,
    estimate: Option<CompressionEstimate>,
    last_outcome: Option<CompressionOutcome>,
    history: Vec<CompressionOutcome>,
    status_message: String,
    error_message: Option<String>,
    is_busy: bool,

    // Google Photos (zero password storage, in-memory token only)
    oauth_client_id: String,
    oauth_auth_url: Option<String>,
    session: Option<InMemorySession>,
    photos_folder: String,
    photos_items: Vec<GooglePhotosItem>,
    pending_approval: Option<ApprovalPopupData>,

    // Safe Replace ("Another Safety") multi-gate workflow
    safe_replace_input: String,
    safe_replace_output: String,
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
            input_path: "tests/sample-videos/sample_1080p_sdr.mp4".to_string(),
            output_path: "tests/sample-videos/gui_optimized.mp4".to_string(),
            mode: CompressionMode::Auto,
            profile: QualityProfile::Balanced,
            manual_codec: CodecFamily::Hevc,
            manual_crf: 24,
            allow_hardware: true,
            include_gps: true,
            evaluate_quality: true,
            preservation_level: PreservationLevel::Full,
            capabilities: None,
            analysis: None,
            estimate: None,
            last_outcome: None,
            history: Vec::new(),
            status_message: "Detecting local media tools & encoders...".to_string(),
            error_message: None,
            is_busy: false,
            oauth_client_id: String::new(),
            oauth_auth_url: None,
            session: None,
            photos_folder: default_folder,
            photos_items: initial_items,
            pending_approval: None,
            safe_replace_input: "tests/sample-videos/sample_1080p_sdr.mp4".to_string(),
            safe_replace_output: "tests/sample-videos/safe_replaced_1080p.mp4".to_string(),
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
                    self.status_message = format!(
                        "Ready · {} encoder(s) available · FFmpeg: {} · ExifTool: {}",
                        caps.encoders.len(),
                        if caps.tools.ffmpeg { "OK" } else { "missing" },
                        if caps.tools.exiftool { "OK" } else { "optional" }
                    );
                    self.capabilities = Some(caps);
                }
                WorkerEvent::Capabilities(Err(e)) => {
                    self.error_message = Some(format!("Encoder detection failed: {e}"));
                }
                WorkerEvent::Analysis(Ok(a)) => {
                    self.is_busy = false;
                    self.error_message = None;
                    self.status_message = format!(
                        "Analyzed {} ({}x{}, {:.2} fps, {})",
                        a.file_name, a.video.width, a.video.height, a.video.frame_rate, a.video.codec_name
                    );
                    self.analysis = Some(a);
                    self.screen = Screen::Details;
                }
                WorkerEvent::Analysis(Err(e)) => {
                    self.is_busy = false;
                    self.error_message = Some(e);
                }
                WorkerEvent::Estimate(Ok(est)) => {
                    self.is_busy = false;
                    self.error_message = None;
                    self.status_message = format!(
                        "Estimated savings: {:.1}% using {}",
                        est.estimated_savings_percent, est.strategy.encoder_name
                    );
                    self.estimate = Some(est);
                }
                WorkerEvent::Estimate(Err(e)) => {
                    self.is_busy = false;
                    self.error_message = Some(e);
                }
                WorkerEvent::Compressed(Ok(outcome)) => {
                    self.is_busy = false;
                    self.error_message = None;
                    self.status_message = format!(
                        "Completed · Saved {:.1}% · Verification: {}",
                        outcome.report.savings_percent,
                        if outcome.report.passed { "PASSED" } else { "CHECK WARNINGS" }
                    );
                    self.history.insert(0, outcome.clone());
                    self.last_outcome = Some(outcome);
                    self.screen = Screen::Comparison;
                }
                WorkerEvent::Compressed(Err(e)) => {
                    self.is_busy = false;
                    self.error_message = Some(e);
                    self.status_message = "Compression failed — original source file untouched.".to_string();
                }
                WorkerEvent::SafeReplaceResult(Ok(state)) => {
                    self.is_busy = false;
                    self.error_message = None;
                    self.status_message = if state.all_automated_gates_passed() {
                        "All 5 safety checks PASSED — explicit confirmation required before deleting original.".to_string()
                    } else {
                        "One or more safety checks failed — deletion is LOCKED.".to_string()
                    };
                    if let Some(ref outcome) = state.outcome {
                        self.last_outcome = Some(outcome.clone());
                    }
                    self.safe_replace_state = Some(state);
                }
                WorkerEvent::SafeReplaceResult(Err(e)) => {
                    self.is_busy = false;
                    self.error_message = Some(e);
                    self.status_message = "Safe Replace stopped — original video is untouched.".to_string();
                }
            }
        }
    }

    fn trigger_analyze(&mut self) {
        let path = PathBuf::from(self.input_path.trim());
        let tx = self.tx.clone();
        self.is_busy = true;
        self.error_message = None;
        self.status_message = "Analyzing video streams...".to_string();
        thread::spawn(move || {
            let res = analyze_video(&path).map_err(|e| e.to_string());
            let _ = tx.send(WorkerEvent::Analysis(res));
        });
    }

    fn trigger_estimate(&mut self) {
        let path = PathBuf::from(self.input_path.trim());
        let mode = self.mode;
        let profile = self.profile;
        let hw = self.allow_hardware;
        let manual = self.current_manual_options();
        let tx = self.tx.clone();
        self.is_busy = true;
        self.error_message = None;
        self.status_message = "Estimating compression strategy...".to_string();
        thread::spawn(move || {
            let res = estimate_compression(&path, mode, profile, hw, manual.as_ref())
                .map_err(|e| e.to_string());
            let _ = tx.send(WorkerEvent::Estimate(res));
        });
    }

    fn trigger_compress(&mut self) {
        let req = CompressionRequest {
            input_path: PathBuf::from(self.input_path.trim()),
            output_path: PathBuf::from(self.output_path.trim()),
            work_dir: None,
            mode: self.mode,
            profile: self.profile,
            preservation_level: self.preservation_level,
            include_gps: self.include_gps,
            allow_hardware_acceleration: self.allow_hardware,
            evaluate_quality: self.evaluate_quality,
            quality_sample_seconds: Some(5.0),
            manual: self.current_manual_options(),
        };

        let mgr = Arc::clone(&self.job_manager);
        let tx = self.tx.clone();
        self.is_busy = true;
        self.error_message = None;
        self.status_message = "Compressing & verifying output (source never overwritten)...".to_string();
        self.screen = Screen::Processing;
        thread::spawn(move || {
            let res = start_compression(&req, &mgr).map_err(|e| e.to_string());
            let _ = tx.send(WorkerEvent::Compressed(res));
        });
    }

    fn current_manual_options(&self) -> Option<ManualOptions> {
        if self.mode == CompressionMode::Manual {
            Some(ManualOptions {
                codec: self.manual_codec,
                crf: Some(self.manual_crf),
                target_bitrate_kbps: None,
                preset: Some("medium".to_string()),
                max_width: None,
                max_height: None,
                max_fps: None,
                audio_bitrate_kbps: None,
                allow_hardware_acceleration: self.allow_hardware,
            })
        } else {
            None
        }
    }

    fn draw_sidebar(&mut self, ctx: &egui::Context) {
        let bg = if self.theme_mode == ThemeMode::OledBlack {
            Color32::BLACK
        } else {
            SIDEBAR_BG
        };
        egui::SidePanel::left("sidebar")
            .exact_width(248.0)
            .frame(egui::Frame::NONE.fill(bg).stroke(Stroke::new(1.0_f32, DIVIDER)).inner_margin(16))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(36.0), egui::Sense::hover());
                    ui.painter().rect_filled(rect, CornerRadius::same(11), ACCENT);
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "SC",
                        semibold_font(14.0),
                        ACCENT_INK,
                    );
                    ui.vertical(|ui| {
                        ui.label(RichText::new("SmartCompress").font(display_font(16.0)).color(TEXT_PRIMARY));
                        ui.horizontal(|ui| {
                            let (dot, _) = ui.allocate_exact_size(Vec2::splat(7.0), egui::Sense::hover());
                            ui.painter().circle_filled(dot.center(), 3.2_f32, EMERALD);
                            ui.label(RichText::new("Fluent Glass · Pure Rust").size(11.0).color(TEXT_SECONDARY));
                        });
                    });
                });

                ui.add_space(14.0);
                ui.add(egui::Separator::default().spacing(4.0));
                ui.add_space(10.0);

                ui.label(RichText::new("WORKSPACE").size(10.0).color(TEXT_TERTIARY));
                ui.add_space(3.0);
                self.nav_button(ui, Screen::Dashboard, "Dashboard");
                self.nav_button(ui, Screen::GooglePhotos, "Google Photos");
                self.nav_button(ui, Screen::SafeReplace, "Safe Replace");
                self.nav_button(ui, Screen::Details, "Video details");
                self.nav_button(ui, Screen::Auto, "Smart Auto");
                self.nav_button(ui, Screen::Manual, "Manual settings");

                ui.add_space(12.0);
                ui.label(RichText::new("RESULTS").size(10.0).color(TEXT_TERTIARY));
                ui.add_space(3.0);
                self.nav_button(ui, Screen::Processing, "Processing");
                self.nav_button(ui, Screen::Comparison, "Comparison");
                self.nav_button(ui, Screen::Metadata, "Metadata report");
                self.nav_button(ui, Screen::History, "History");

                ui.add_space(12.0);
                ui.label(RichText::new("SYSTEM").size(10.0).color(TEXT_TERTIARY));
                ui.add_space(3.0);
                self.nav_button(ui, Screen::Settings, "Settings");

                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    egui::Frame::NONE
                        .fill(GLASS_TILE)
                        .stroke(Stroke::new(1.0_f32, GLASS_BORDER))
                        .corner_radius(CornerRadius::same(12))
                        .inner_margin(14)
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.vertical(|ui| {
                                ui.label(RichText::new("SmartCompress Core v0.1").font(semibold_font(12.0)).color(TEXT_PRIMARY));
                                ui.label(RichText::new("InalSans · Bricolage · egui").size(11.0).color(TEXT_TERTIARY));
                                ui.label(RichText::new("Originals never overwritten").size(11.0).color(EMERALD));
                            });
                        });
                });
            });
    }

    fn nav_button(&mut self, ui: &mut egui::Ui, target: Screen, label: &str) {
        let active = self.screen == target;
        let desired = Vec2::new(ui.available_width(), 34.0);
        let (rect, resp) = ui.allocate_exact_size(desired, egui::Sense::click());

        let bg = if active {
            GLASS_HOVER
        } else if resp.hovered() {
            GLASS_TILE
        } else {
            Color32::TRANSPARENT
        };

        if bg != Color32::TRANSPARENT {
            ui.painter().rect_filled(rect, CornerRadius::same(8), bg);
            if active {
                // Fluent / rustyfiles signature vertical accent selection pill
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

        if resp.clicked() {
            self.screen = target;
        }
    }

    fn draw_dashboard(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("SMART QUALITY ENGINE · FLUENT GLASS").size(11.0).color(ACCENT));
        ui.add_space(4.0);
        ui.label(RichText::new("Make your videos smaller.").font(display_font(32.0)).color(TEXT_PRIMARY));
        ui.label(RichText::new("Keep the moments, recording dates, GPS, and HDR. Save the storage.").size(14.5).color(TEXT_SECONDARY));
        ui.add_space(20.0);

        glass_card(ui, |ui| {
            ui.label(RichText::new("Input Video Path").font(semibold_font(13.5)).color(TEXT_PRIMARY));
            ui.add_space(4.0);
            ui.add(egui::TextEdit::singleline(&mut self.input_path).desired_width(f32::INFINITY).margin(Vec2::new(10.0, 8.0)));
            ui.add_space(12.0);
            ui.label(RichText::new("Output Video Path (never overwrites source)").font(semibold_font(13.5)).color(TEXT_PRIMARY));
            ui.add_space(4.0);
            ui.add(egui::TextEdit::singleline(&mut self.output_path).desired_width(f32::INFINITY).margin(Vec2::new(10.0, 8.0)));
            ui.add_space(16.0);

            ui.horizontal(|ui| {
                if ui.add_enabled(!self.is_busy, fluent_primary_btn("Analyze Video")).clicked() {
                    self.trigger_analyze();
                }
                if ui.add_enabled(!self.is_busy, fluent_secondary_btn("Estimate Savings")).clicked() {
                    self.trigger_estimate();
                }
                if ui.add_enabled(!self.is_busy, fluent_primary_btn("Start Compression")).clicked() {
                    self.trigger_compress();
                }
            });
        });

        ui.add_space(16.0);
        if let Some(est) = &self.estimate {
            glass_card(ui, |ui| {
                ui.label(RichText::new("Estimated Strategy").font(semibold_font(15.0)).color(TEXT_PRIMARY));
                ui.add_space(4.0);
                ui.label(RichText::new(&est.strategy.reason).color(TEXT_SECONDARY));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("Encoder: {}", est.strategy.encoder_name)).color(ACCENT));
                    ui.label(RichText::new("·").color(TEXT_TERTIARY));
                    ui.label(RichText::new(format!("Est. Savings: {:.1}%", est.estimated_savings_percent)).color(EMERALD));
                    ui.label(RichText::new("·").color(TEXT_TERTIARY));
                    ui.label(RichText::new(format!("Target VMAF: {:.0}+", est.target_vmaf)).color(TEXT_PRIMARY));
                });
            });
        }
    }

    fn draw_details(&self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Video Details").font(display_font(28.0)).color(TEXT_PRIMARY));
        ui.add_space(12.0);
        if let Some(a) = &self.analysis {
            glass_card(ui, |ui| {
                kv_row(ui, "File", &a.file_name);
                kv_row(ui, "Format", &a.format_name);
                kv_row(ui, "Size", &format!("{:.2} MB", a.file_size_bytes as f64 / 1_048_576.0));
                kv_row(ui, "Resolution", &format!("{} × {}", a.video.width, a.video.height));
                kv_row(ui, "Frame Rate", &format!("{:.2} fps", a.video.frame_rate));
                kv_row(ui, "Codec", &a.video.codec_name);
                kv_row(ui, "Bitrate", &format!("{:.2} Mbps", a.overall_bitrate_bps as f64 / 1_000_000.0));
                kv_row(ui, "HDR", if a.video.is_hdr { "Yes (10-bit/HDR)" } else { "No (SDR)" });
                kv_row(ui, "Rotation", &format!("{}°", a.video.rotation));
                kv_row(ui, "Audio Streams", &a.audio_streams.len().to_string());
            });
        } else {
            glass_card(ui, |ui| {
                ui.label(RichText::new("No video analyzed yet. Go to Dashboard and click Analyze Video.").color(TEXT_SECONDARY));
            });
        }
    }

    fn draw_auto(&mut self, ui: &mut egui::Ui) {
        self.mode = CompressionMode::Auto;
        ui.label(RichText::new("Smart Auto Mode").font(display_font(28.0)).color(TEXT_PRIMARY));
        ui.label(RichText::new("Quality-first profile selection with automatic metadata preservation.").color(TEXT_SECONDARY));
        ui.add_space(14.0);

        glass_card(ui, |ui| {
            ui.radio_value(&mut self.profile, QualityProfile::MaxQuality, "Maximum Quality (VMAF 97+ target, conservative)");
            ui.radio_value(&mut self.profile, QualityProfile::Balanced, "Balanced (VMAF 95+ target, recommended)");
            ui.radio_value(&mut self.profile, QualityProfile::MaxSavings, "Maximum Savings (prefers AV1 where supported)");
            ui.add_space(10.0);
            ui.checkbox(&mut self.allow_hardware, "Use hardware acceleration when runtime-available");
            ui.checkbox(&mut self.include_gps, "Preserve GPS location coordinates");
            ui.checkbox(&mut self.evaluate_quality, "Evaluate visual quality (VMAF / SSIM fallback)");
        });
    }

    fn draw_manual(&mut self, ui: &mut egui::Ui) {
        self.mode = CompressionMode::Manual;
        ui.label(RichText::new("Manual Encoding Controls").font(display_font(28.0)).color(TEXT_PRIMARY));
        ui.add_space(14.0);

        glass_card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Codec:").font(semibold_font(13.5)));
                ui.radio_value(&mut self.manual_codec, CodecFamily::H264, "H.264");
                ui.radio_value(&mut self.manual_codec, CodecFamily::Hevc, "HEVC (hvc1)");
                ui.radio_value(&mut self.manual_codec, CodecFamily::Av1, "AV1");
            });
            ui.add_space(8.0);
            ui.add(egui::Slider::new(&mut self.manual_crf, 14..=36).text("CRF Quality (lower = better quality)"));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Preservation:").font(semibold_font(13.5)));
                ui.radio_value(&mut self.preservation_level, PreservationLevel::Full, "Full");
                ui.radio_value(&mut self.preservation_level, PreservationLevel::Compatible, "Compatible");
                ui.radio_value(&mut self.preservation_level, PreservationLevel::BestEffort, "Best effort");
            });
            ui.add_space(8.0);
            ui.checkbox(&mut self.allow_hardware, "Allow hardware acceleration");
        });
    }

    fn draw_processing(&self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Processing Pipeline").font(display_font(28.0)).color(TEXT_PRIMARY));
        ui.add_space(12.0);
        glass_card(ui, |ui| {
            if self.is_busy {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new(&self.status_message).color(TEXT_PRIMARY));
                });
            } else {
                ui.label(RichText::new(&self.status_message).color(EMERALD));
            }
        });
    }

    fn draw_comparison(&self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Before / After Comparison").font(display_font(28.0)).color(TEXT_PRIMARY));
        ui.add_space(12.0);
        if let Some(out) = &self.last_outcome {
            let r = &out.report;
            glass_card(ui, |ui| {
                kv_row(ui, "Original Size", &format!("{:.2} MB", r.source_size_bytes as f64 / 1_048_576.0));
                kv_row(ui, "Compressed Size", &format!("{:.2} MB", r.output_size_bytes as f64 / 1_048_576.0));
                kv_row(ui, "Saved", &format!("{:.1}%", r.savings_percent));
                kv_row(ui, "Encoder", &out.strategy.encoder_name);
                kv_row(ui, "Encoding Time", &format!("{} ms", r.encoding_time_ms));
                if let Some(q) = &r.quality_metric {
                    kv_row(ui, "Quality Score", &q.summary);
                }
                kv_row(ui, "Metadata Verified", if r.passed { "PASSED" } else { "FAILED / CHECK WARNINGS" });
                kv_row(ui, "Manifest Sidecar", &out.metadata_manifest_path);
                kv_row(ui, "Verification Report", &out.verification_report_path);
            });
        } else {
            glass_card(ui, |ui| {
                ui.label(RichText::new("Run a compression job from Dashboard to inspect before/after results.").color(TEXT_SECONDARY));
            });
        }
    }

    fn draw_metadata(&self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Metadata Verification Report").font(display_font(28.0)).color(TEXT_PRIMARY));
        ui.add_space(12.0);
        if let Some(out) = &self.last_outcome {
            glass_card(ui, |ui| {
                egui::Grid::new("metadata_checks")
                    .striped(true)
                    .spacing([18.0, 10.0])
                    .show(ui, |ui| {
                        ui.label(RichText::new("FIELD").font(semibold_font(12.0)).color(TEXT_TERTIARY));
                        ui.label(RichText::new("ORIGINAL").font(semibold_font(12.0)).color(TEXT_TERTIARY));
                        ui.label(RichText::new("OUTPUT").font(semibold_font(12.0)).color(TEXT_TERTIARY));
                        ui.label(RichText::new("STATUS").font(semibold_font(12.0)).color(TEXT_TERTIARY));
                        ui.end_row();

                        for c in &out.report.checks {
                            let color = match c.status {
                                CheckStatus::Preserved => EMERALD,
                                CheckStatus::Warning | CheckStatus::Modified => AMBER,
                                CheckStatus::Missing | CheckStatus::Failed => DANGER,
                            };
                            ui.label(RichText::new(&c.field).font(semibold_font(13.0)).color(TEXT_PRIMARY));
                            ui.label(c.expected.as_deref().unwrap_or("—"));
                            ui.label(c.actual.as_deref().unwrap_or("—"));
                            ui.label(RichText::new(format!("{:?}", c.status)).color(color).font(semibold_font(12.5)));
                            ui.end_row();
                        }
                    });
            });
        } else {
            glass_card(ui, |ui| {
                ui.label(RichText::new("No verification report yet. Compress a video to populate.").color(TEXT_SECONDARY));
            });
        }
    }

    fn draw_history(&self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Compression History").font(display_font(28.0)).color(TEXT_PRIMARY));
        ui.add_space(12.0);
        if self.history.is_empty() {
            glass_card(ui, |ui| {
                ui.label(RichText::new("No jobs completed in this session yet.").color(TEXT_SECONDARY));
            });
        } else {
            for item in &self.history {
                glass_card(ui, |ui| {
                    kv_row(ui, "Job", &item.job_id);
                    kv_row(ui, "Output", &item.output_video_path);
                    kv_row(ui, "Saved", &format!("{:.1}%", item.report.savings_percent));
                });
                ui.add_space(8.0);
            }
        }
    }

    fn draw_settings(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        ui.label(RichText::new("Settings & Appearance").font(display_font(28.0)).color(TEXT_PRIMARY));
        ui.add_space(12.0);
        glass_card(ui, |ui| {
            ui.label(RichText::new("Theme (rustyfiles palette)").font(semibold_font(14.0)).color(TEXT_PRIMARY));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.radio_value(&mut self.theme_mode, ThemeMode::DarkGlass, "Dark Glass (Fluent Mica)").changed() {
                    apply_fluent_glass_theme(ctx, self.theme_mode);
                }
                if ui.radio_value(&mut self.theme_mode, ThemeMode::OledBlack, "OLED Pure Black").changed() {
                    apply_fluent_glass_theme(ctx, self.theme_mode);
                }
            });
            ui.add_space(10.0);
            ui.checkbox(&mut self.allow_hardware, "Enable runtime hardware encoder probing");
            ui.checkbox(&mut self.include_gps, "Preserve GPS coordinates by default");
            ui.checkbox(&mut self.evaluate_quality, "Run perceptual quality check after encoding");
            ui.add_space(10.0);
            if let Some(caps) = &self.capabilities {
                ui.separator();
                ui.label(RichText::new(format!("Platform: {} ({})", caps.platform, caps.arch)).color(TEXT_TERTIARY));
                ui.label(
                    RichText::new(format!(
                        "Usable encoders: {}",
                        caps.encoders.iter().map(|e| e.name.as_str()).collect::<Vec<_>>().join(", ")
                    ))
                    .color(TEXT_PRIMARY),
                );
            }
        });
    }

    fn draw_google_photos(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("GOOGLE PHOTOS · SECURE PKCE & LOCAL MODE").size(11.0).color(ACCENT));
        ui.add_space(4.0);
        ui.label(RichText::new("Google Photos Library").font(display_font(28.0)).color(TEXT_PRIMARY));
        ui.label(
            RichText::new("Open any photo or video to see an automatic compression & metadata approval popup before anything runs.")
                .color(TEXT_SECONDARY),
        );
        ui.add_space(14.0);

        egui::Frame::NONE
            .fill(Color32::from_rgba_unmultiplied(108, 203, 95, 22))
            .stroke(Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(108, 203, 95, 95)))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(12)
            .show(ui, |ui| {
                ui.label(
                    RichText::new("Zero passwords stored or transmitted · OAuth 2.0 PKCE runs in your browser · Tokens stay in memory only and wipe on Sign Out · Originals never overwritten.")
                        .size(12.0)
                        .color(EMERALD),
                );
            });
        ui.add_space(14.0);

        glass_card(ui, |ui| {
            ui.label(RichText::new("Google Account Sign-In (OAuth 2.0 PKCE)").font(semibold_font(15.0)).color(TEXT_PRIMARY));
            ui.label(
                RichText::new("SmartCompress never asks for your Google password. Sign-in opens Google directly using the Photos Picker API scope.")
                    .size(12.0)
                    .color(TEXT_SECONDARY),
            );
            ui.add_space(8.0);
            if let Some(session) = &self.session {
                ui.label(
                    RichText::new(format!(
                        "Signed in (in-memory only): {}",
                        session.email_hint().unwrap_or("Google Account")
                    ))
                    .color(EMERALD),
                );
                ui.add_space(8.0);
                if ui.add(fluent_secondary_btn("Sign Out & Wipe Token")).clicked() {
                    if let Some(mut s) = self.session.take() {
                        s.wipe();
                    }
                    self.oauth_auth_url = None;
                    self.status_message = "Signed out — in-memory OAuth token securely wiped.".to_string();
                }
            } else {
                ui.label(RichText::new("Google Cloud Desktop OAuth Client ID (public, no secret needed):").size(12.0).color(TEXT_TERTIARY));
                ui.add_space(3.0);
                ui.add(
                    egui::TextEdit::singleline(&mut self.oauth_client_id)
                        .hint_text("xxxx.apps.googleusercontent.com")
                        .desired_width(f32::INFINITY)
                        .margin(Vec2::new(10.0, 8.0)),
                );
                ui.add_space(8.0);
                if ui.add(fluent_primary_btn("Generate Secure Sign-In Link (PKCE)")).clicked() {
                    match OAuthPkceConfig::for_desktop(self.oauth_client_id.clone(), 53123) {
                        Ok(cfg) => {
                            let pkce = PkceChallenge::generate();
                            self.oauth_auth_url = Some(pkce.build_auth_url(&cfg));
                            self.error_message = None;
                            self.status_message = "PKCE OAuth link ready — open it in your browser to sign in directly with Google.".to_string();
                        }
                        Err(e) => self.error_message = Some(e.to_string()),
                    }
                }
                if let Some(url) = &self.oauth_auth_url {
                    ui.add_space(8.0);
                    ui.label(RichText::new("Open in your system browser (no password ever enters SmartCompress):").size(11.5).color(TEXT_TERTIARY));
                    ui.add(egui::TextEdit::singleline(&mut url.clone()).desired_width(f32::INFINITY));
                }
            }
        });

        ui.add_space(14.0);

        glass_card(ui, |ui| {
            ui.label(RichText::new("Browse Google Photos / Takeout Folder (100% Offline)").font(semibold_font(15.0)).color(TEXT_PRIMARY));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.photos_folder).desired_width(420.0).margin(Vec2::new(10.0, 7.0)));
                if ui.add(fluent_secondary_btn("Scan Folder")).clicked() {
                    match scan_local_folder(&PathBuf::from(self.photos_folder.trim())) {
                        Ok(items) => {
                            self.status_message = format!("Loaded {} item(s) locally.", items.len());
                            self.photos_items = items;
                            self.error_message = None;
                        }
                        Err(e) => self.error_message = Some(e.to_string()),
                    }
                }
            });
            ui.add_space(12.0);

            if self.photos_items.is_empty() {
                ui.label(RichText::new("No photos or videos found in this folder.").color(TEXT_SECONDARY));
            } else {
                let mut clicked_item: Option<GooglePhotosItem> = None;
                for item in &self.photos_items {
                    egui::Frame::NONE
                        .fill(GLASS_TILE)
                        .stroke(Stroke::new(1.0_f32, GLASS_BORDER))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(12)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let badge = match item.kind {
                                    MediaKind::Video => "VIDEO",
                                    MediaKind::Photo => "PHOTO",
                                };
                                ui.label(RichText::new(badge).size(10.5).font(semibold_font(10.5)).color(ACCENT));
                                ui.label(RichText::new(&item.filename).font(semibold_font(13.5)).color(TEXT_PRIMARY));
                                ui.label(RichText::new(format!("{:.2} MB", item.size_bytes as f64 / 1_048_576.0)).color(TEXT_TERTIARY));
                                if item.is_hdr {
                                    ui.label(RichText::new("HDR").size(10.5).font(semibold_font(10.5)).color(AMBER));
                                }
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui.add(fluent_primary_btn("Open & Preview")).clicked() {
                                        clicked_item = Some(item.clone());
                                    }
                                });
                            });
                        });
                    ui.add_space(8.0);
                }

                if let Some(item) = clicked_item {
                    self.pending_approval = Some(ApprovalPopupData::build_for_item(
                        item,
                        self.profile,
                        self.allow_hardware,
                    ));
                }
            }
        });
    }

    fn draw_approval_modal(&mut self, ctx: &egui::Context) {
        let Some(mut popup) = self.pending_approval.take() else {
            return;
        };

        let mut close_modal = false;
        let mut approve_compress = false;

        egui::Window::new("Compress this item? — User Approval Required")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .fixed_size([520.0, 340.0])
            .frame(
                egui::Frame::NONE
                    .fill(GLASS_TILE_STRONG)
                    .stroke(Stroke::new(1.2_f32, ACCENT))
                    .corner_radius(CornerRadius::same(14))
                    .inner_margin(22),
            )
            .show(ctx, |ui| {
                ui.label(RichText::new(&popup.item.filename).font(display_font(20.0)).color(TEXT_PRIMARY));
                ui.add_space(8.0);
                kv_row(ui, "Type", match popup.item.kind { MediaKind::Video => "Video", MediaKind::Photo => "Photo" });
                kv_row(ui, "Original Size", &format!("{:.2} MB", popup.item.size_bytes as f64 / 1_048_576.0));
                kv_row(
                    ui,
                    "Estimated Size",
                    &format!(
                        "{:.2} MB (save ~{:.1}%)",
                        popup.estimated_output_bytes as f64 / 1_048_576.0,
                        popup.estimated_savings_percent
                    ),
                );
                if let (Some(w), Some(h)) = (popup.item.width, popup.item.height) {
                    kv_row(ui, "Resolution", &format!("{w} × {h}"));
                }
                if let Some(ref c) = popup.item.codec {
                    kv_row(ui, "Codec", c);
                }
                if let Some(ref dt) = popup.item.creation_time {
                    kv_row(ui, "Recording Date", dt);
                }
                if popup.item.is_hdr {
                    kv_row(ui, "HDR", "Yes — 10-bit color profile will be preserved");
                }
                kv_row(ui, "Recommended Engine", &popup.recommended_encoder);
                kv_row(ui, "Target Quality", &popup.target_quality);
                ui.add_space(8.0);
                ui.label(RichText::new(&popup.strategy_reason).size(12.0).color(TEXT_SECONDARY));
                ui.add_space(8.0);
                ui.label(RichText::new(&popup.security_note).size(11.5).color(EMERALD));
                ui.add_space(14.0);

                ui.horizontal(|ui| {
                    if ui.add(fluent_primary_btn("Approve & Compress")).clicked() {
                        popup.user_approved = true;
                        approve_compress = true;
                        close_modal = true;
                    }
                    if ui.add(fluent_secondary_btn("Cancel / Keep Original")).clicked() {
                        close_modal = true;
                    }
                });
            });

        if approve_compress && popup.ensure_approved().is_ok() {
            if let Some(src_path) = popup.item.local_path {
                let stem = src_path.file_stem().and_then(|s| s.to_str()).unwrap_or("video");
                let ext = src_path.extension().and_then(|e| e.to_str()).unwrap_or("mp4");
                let out_path = src_path
                    .parent()
                    .unwrap_or_else(|| std::path::Path::new("."))
                    .join(format!("optimized_{stem}.{ext}"));
                self.input_path = src_path.display().to_string();
                self.output_path = out_path.display().to_string();
                if popup.item.kind == MediaKind::Video {
                    self.trigger_compress();
                } else {
                    self.status_message = format!("Approved photo {} — ready for lossless-metadata export.", popup.item.filename);
                }
            }
        } else if !close_modal {
            self.pending_approval = Some(popup);
        }
    }

    fn trigger_safe_replace(&mut self) {
        let src = PathBuf::from(self.safe_replace_input.trim());
        let out = PathBuf::from(self.safe_replace_output.trim());
        let name = src
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "video.mp4".to_string());
        let profile = self.profile;
        let hw = self.allow_hardware;
        let eval_q = self.evaluate_quality;
        let tx = self.tx.clone();

        self.is_busy = true;
        self.error_message = None;
        self.status_message = "Running 5 automated safety gates (download, compress, upload-stage, metadata, playback)...".to_string();
        self.safe_replace_state = Some(SafeReplaceState::new(name.clone(), src.clone(), false));

        thread::spawn(move || {
            let mut state = SafeReplaceState::new(name, src, false);
            let work_dir = out.parent().unwrap_or_else(|| std::path::Path::new(".")).to_path_buf();
            let result = (|| -> Result<SafeReplaceState, google_photos::SafetyError> {
                state.step_download_or_stage(&work_dir)?;
                state.step_compress(&out, profile, hw, eval_q)?;
                state.step_verify_upload_ready()?;
                state.step_verify_metadata()?;
                state.step_verify_playback()?;
                Ok(state)
            })();
            let _ = tx.send(WorkerEvent::SafeReplaceResult(result.map_err(|e| e.to_string())));
        });
    }

    fn draw_safe_replace(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("ANOTHER SAFETY · 6-GATE VERIFIED REPLACE").size(11.0).color(ACCENT));
        ui.add_space(4.0);
        ui.label(RichText::new("Safe Replace Workflow").font(display_font(28.0)).color(TEXT_PRIMARY));
        ui.label(
            RichText::new("Download -> Compress -> Upload -> Verify Metadata -> Full Playback Check -> Explicit Final Confirmation before deleting original.")
                .color(TEXT_SECONDARY),
        );
        ui.add_space(14.0);

        glass_card(ui, |ui| {
            ui.label(RichText::new("Source Video (Google Photos / Local)").font(semibold_font(13.5)).color(TEXT_PRIMARY));
            ui.add_space(4.0);
            ui.add(egui::TextEdit::singleline(&mut self.safe_replace_input).desired_width(f32::INFINITY).margin(Vec2::new(10.0, 7.0)));
            ui.add_space(10.0);
            ui.label(RichText::new("Compressed Verified Output Path").font(semibold_font(13.5)).color(TEXT_PRIMARY));
            ui.add_space(4.0);
            ui.add(egui::TextEdit::singleline(&mut self.safe_replace_output).desired_width(f32::INFINITY).margin(Vec2::new(10.0, 7.0)));
            ui.add_space(14.0);

            ui.horizontal(|ui| {
                if ui.add_enabled(!self.is_busy, fluent_primary_btn("Run 5 Safety Checks")).clicked() {
                    self.trigger_safe_replace();
                }
                if self.is_busy {
                    ui.spinner();
                    ui.label(RichText::new("Verifying safety gates...").color(ACCENT));
                }
            });
        });

        ui.add_space(14.0);

        // 6-Gate Safety Checklist Card
        glass_card(ui, |ui| {
            ui.label(RichText::new("6-Gate Safety Verification Checklist").font(semibold_font(15.0)).color(TEXT_PRIMARY));
            ui.add_space(10.0);

            let (dl, cmp, up, meta, play, confirmed, deleted, meta_note, play_note, up_note) = match &self.safe_replace_state {
                Some(s) => (
                    s.download_status,
                    s.compress_status,
                    s.upload_status,
                    s.metadata_verify_status,
                    s.playback_status,
                    s.user_confirmed_delete,
                    s.original_deleted,
                    s.metadata_summary.clone(),
                    s.playback_note.clone(),
                    s.upload_note.clone(),
                ),
                None => (
                    GateStatus::Pending,
                    GateStatus::Pending,
                    GateStatus::Pending,
                    GateStatus::Pending,
                    GateStatus::Pending,
                    false,
                    false,
                    None,
                    None,
                    None,
                ),
            };

            gate_row(ui, "1. Download / Stage to Isolated Workspace", dl, None);
            gate_row(ui, "2. Compress (Preserve Date, GPS, HDR)", cmp, None);
            gate_row(ui, "3. Upload / Verify Ready for Google Photos", up, up_note.as_deref());
            gate_row(ui, "4. Verify Previous vs. Present Metadata", meta, meta_note.as_deref());
            gate_row(ui, "5. Run / Full-Stream Decode Check (ffmpeg)", play, play_note.as_deref());
            gate_row(
                ui,
                "6. Explicit Final User Confirmation & Delete",
                if deleted { GateStatus::Passed } else if confirmed { GateStatus::InProgress } else { GateStatus::Pending },
                if deleted { Some("Original deleted after all 6 gates passed.") } else { None },
            );

            ui.add_space(12.0);
            ui.label(
                RichText::new("Note: Google Photos APIs never allow third-party apps to silently delete cloud originals. For remote cloud items, delete manually in Google Photos after verifying the uploaded copy.")
                    .size(11.5)
                    .color(TEXT_TERTIARY),
            );
        });

        // Final confirmation & guarded delete panel
        if let Some(state) = &mut self.safe_replace_state {
            if state.all_automated_gates_passed() && !state.original_deleted {
                ui.add_space(14.0);
                glass_card(ui, |ui| {
                    ui.label(RichText::new("Final Confirmation Required").font(semibold_font(15.0)).color(EMERALD));
                    ui.add_space(6.0);
                    ui.checkbox(
                        &mut state.user_confirmed_delete,
                        "I verified the compressed video, metadata comparison, and full playback — allow deleting the original local file.",
                    );
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        let can_delete = state.user_confirmed_delete && !state.is_remote_google_photos;
                        let del_btn = egui::Button::new(RichText::new("Confirm & Delete Original").font(semibold_font(13.0)).color(Color32::WHITE))
                            .fill(if can_delete { Color32::from_rgb(196, 43, 28) } else { GLASS_TILE })
                            .corner_radius(CornerRadius::same(7))
                            .min_size(Vec2::new(190.0, 34.0));

                        if ui.add_enabled(can_delete, del_btn).clicked() {
                            match state.confirm_and_delete_original() {
                                Ok(()) => {
                                    state.cleanup_staging();
                                    self.error_message = None;
                                    self.status_message = "Original deleted safely after all 6 gates passed.".to_string();
                                }
                                Err(e) => self.error_message = Some(e.to_string()),
                            }
                        }
                        if ui.add(fluent_secondary_btn("Keep Both Files")).clicked() {
                            state.cleanup_staging();
                            self.status_message = "Kept both original and compressed videos safely.".to_string();
                        }
                    });
                });
            }
        }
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
    ui.add_space(5.0);
}

impl eframe::App for SmartCompressApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_events();
        if self.is_busy || self.capabilities.is_none() {
            ctx.request_repaint_after(std::time::Duration::from_millis(80));
        }

        // Paint subtle Mica ambient sky-cyan glow behind the translucent panels
        let screen_rect = ctx.screen_rect();
        if self.theme_mode == ThemeMode::DarkGlass {
            let bg_painter = ctx.layer_painter(egui::LayerId::background());
            bg_painter.rect_filled(screen_rect, CornerRadius::ZERO, WINDOW_BG);
            bg_painter.circle_filled(
                egui::pos2(screen_rect.right() - 120.0, 40.0),
                320.0,
                Color32::from_rgba_unmultiplied(96, 205, 255, 22),
            );
            bg_painter.circle_filled(
                egui::pos2(120.0, screen_rect.bottom() - 40.0),
                280.0,
                Color32::from_rgba_unmultiplied(108, 203, 95, 14),
            );
        }

        self.draw_sidebar(ctx);

        let content_bg = if self.theme_mode == ThemeMode::OledBlack {
            Color32::BLACK
        } else {
            CONTENT_BG
        };

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(content_bg).inner_margin(30))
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
                        Screen::SafeReplace => self.draw_safe_replace(ui),
                        Screen::Details => self.draw_details(ui),
                        Screen::Auto => self.draw_auto(ui),
                        Screen::Manual => self.draw_manual(ui),
                        Screen::Processing => self.draw_processing(ui),
                        Screen::Comparison => self.draw_comparison(ui),
                        Screen::Metadata => self.draw_metadata(ui),
                        Screen::History => self.draw_history(ui),
                        Screen::Settings => self.draw_settings(ctx, ui),
                    }

                    ui.add_space(20.0);
                    ui.label(RichText::new(&self.status_message).size(12.0).color(TEXT_TERTIARY));
                });
            });

        self.draw_approval_modal(ctx);
    }
}

/// Renders a Fluent / Liquid Glass card with a subtle 1px top-edge specular highlight.
fn glass_card(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui)) {
    let resp = egui::Frame::NONE
        .fill(GLASS_TILE)
        .stroke(Stroke::new(1.0_f32, GLASS_BORDER))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(18)
        .show(ui, add_contents);

    let r = resp.response.rect;
    ui.painter().line_segment(
        [egui::pos2(r.left() + 12.0, r.top() + 0.5), egui::pos2(r.right() - 12.0, r.top() + 0.5)],
        Stroke::new(1.0_f32, GLASS_SPECULAR),
    );
}

fn fluent_primary_btn(label: &str) -> egui::Button<'_> {
    egui::Button::new(RichText::new(label).font(semibold_font(13.0)).color(ACCENT_INK))
        .fill(ACCENT)
        .corner_radius(CornerRadius::same(7))
        .min_size(Vec2::new(132.0, 34.0))
}

fn fluent_secondary_btn(label: &str) -> egui::Button<'_> {
    egui::Button::new(RichText::new(label).font(semibold_font(13.0)).color(TEXT_PRIMARY))
        .fill(GLASS_TILE)
        .stroke(Stroke::new(1.0_f32, GLASS_BORDER))
        .corner_radius(CornerRadius::same(7))
        .min_size(Vec2::new(132.0, 34.0))
}

fn kv_row(ui: &mut egui::Ui, key: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("{key}:")).font(semibold_font(13.0)).color(TEXT_TERTIARY));
        ui.label(RichText::new(value).color(TEXT_PRIMARY));
    });
    ui.add_space(4.0);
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

    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, "inal_regular".to_owned());

    fonts
        .families
        .insert(FontFamily::Name("semibold".into()), vec!["inal_semibold".to_owned()]);
    fonts
        .families
        .insert(FontFamily::Name("display".into()), vec!["bricolage_semibold".to_owned(), "inal_semibold".to_owned()]);

    ctx.set_fonts(fonts);
}

fn apply_fluent_glass_theme(ctx: &egui::Context, mode: ThemeMode) {
    let mut visuals = egui::Visuals::dark();
    visuals.window_fill = if mode == ThemeMode::OledBlack { Color32::BLACK } else { WINDOW_BG };
    visuals.panel_fill = if mode == ThemeMode::OledBlack { Color32::BLACK } else { CONTENT_BG };
    visuals.override_text_color = Some(TEXT_PRIMARY);
    visuals.widgets.noninteractive.bg_fill = GLASS_TILE;
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.inactive.bg_fill = Color32::from_rgba_unmultiplied(255, 255, 255, 16);
    visuals.widgets.hovered.bg_fill = GLASS_HOVER;
    visuals.widgets.active.bg_fill = Color32::from_rgba_unmultiplied(255, 255, 255, 28);
    visuals.selection.bg_fill = ACCENT;
    visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT_INK);
    ctx.set_visuals(visuals);
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("SmartCompress — Fluent Glass (Pure Rust)")
            .with_inner_size([1160.0, 760.0])
            .with_min_inner_size([840.0, 560.0]),
        ..Default::default()
    };
    eframe::run_native(
        "SmartCompress",
        options,
        Box::new(|cc| Ok(Box::new(SmartCompressApp::new(cc)))),
    )
}
