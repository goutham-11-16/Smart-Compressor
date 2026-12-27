use eframe::egui::{self, Color32, CornerRadius, FontId, RichText, Stroke, Vec2};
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

const BG: Color32 = Color32::from_rgb(8, 11, 17);
const SIDEBAR_BG: Color32 = Color32::from_rgb(11, 16, 26);
const CARD_BG: Color32 = Color32::from_rgb(18, 25, 38);
const BORDER: Color32 = Color32::from_rgb(38, 49, 68);
const TEXT: Color32 = Color32::from_rgb(241, 245, 249);
const MUTED: Color32 = Color32::from_rgb(130, 148, 173);
const ACCENT: Color32 = Color32::from_rgb(59, 130, 246);
const EMERALD: Color32 = Color32::from_rgb(16, 185, 129);
const AMBER: Color32 = Color32::from_rgb(245, 158, 11);
const ROSE: Color32 = Color32::from_rgb(244, 63, 94);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Screen {
    Dashboard,
    Details,
    Auto,
    Manual,
    Processing,
    Comparison,
    Metadata,
    History,
    Settings,
}

enum WorkerEvent {
    Capabilities(Result<SystemCapabilities, String>),
    Analysis(Result<MediaAnalysis, String>),
    Estimate(Result<CompressionEstimate, String>),
    Compressed(Result<CompressionOutcome, String>),
}

struct SmartCompressApp {
    screen: Screen,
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

    job_manager: Arc<JobManager>,
    tx: Sender<WorkerEvent>,
    rx: Receiver<WorkerEvent>,
}

impl SmartCompressApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        apply_obsidian_theme(&cc.egui_ctx);
        let (tx, rx) = channel();
        let tx_init = tx.clone();
        thread::spawn(move || {
            let res = detect_encoders().map_err(|e| e.to_string());
            let _ = tx_init.send(WorkerEvent::Capabilities(res));
        });

        Self {
            screen: Screen::Dashboard,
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
        let manual = if mode == CompressionMode::Manual {
            Some(ManualOptions {
                codec: self.manual_codec,
                crf: Some(self.manual_crf),
                target_bitrate_kbps: None,
                preset: Some("medium".to_string()),
                max_width: None,
                max_height: None,
                max_fps: None,
                audio_bitrate_kbps: None,
                allow_hardware_acceleration: hw,
            })
        } else {
            None
        };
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
        let manual = if self.mode == CompressionMode::Manual {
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
        };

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
            manual,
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

    fn draw_sidebar(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("sidebar")
            .exact_width(240.0)
            .frame(egui::Frame::NONE.fill(SIDEBAR_BG).stroke(Stroke::new(1.0, BORDER)).inner_margin(16))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(34.0), egui::Sense::hover());
                    ui.painter().rect_filled(rect, CornerRadius::same(10), ACCENT);
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "SC",
                        FontId::proportional(14.0),
                        Color32::WHITE,
                    );
                    ui.vertical(|ui| {
                        ui.label(RichText::new("SmartCompress").size(15.5).strong().color(TEXT));
                        ui.label(RichText::new("● Offline · Pure Rust").size(11.0).color(EMERALD));
                    });
                });

                ui.add_space(12.0);
                ui.separator();
                ui.add_space(8.0);

                ui.label(RichText::new("WORKSPACE").size(10.0).strong().color(MUTED));
                self.nav_button(ui, Screen::Dashboard, "Dashboard");
                self.nav_button(ui, Screen::Details, "Video details");
                self.nav_button(ui, Screen::Auto, "Smart Auto");
                self.nav_button(ui, Screen::Manual, "Manual settings");

                ui.add_space(10.0);
                ui.label(RichText::new("RESULTS").size(10.0).strong().color(MUTED));
                self.nav_button(ui, Screen::Processing, "Processing");
                self.nav_button(ui, Screen::Comparison, "Comparison");
                self.nav_button(ui, Screen::Metadata, "Metadata report");
                self.nav_button(ui, Screen::History, "History");

                ui.add_space(10.0);
                ui.label(RichText::new("SYSTEM").size(10.0).strong().color(MUTED));
                self.nav_button(ui, Screen::Settings, "Settings");

                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    card_frame().show(ui, |ui| {
                        ui.label(RichText::new("SmartCompress Core v0.1").size(11.5).strong().color(TEXT));
                        ui.label(RichText::new("100% Native Rust · egui").size(11.0).color(MUTED));
                        ui.label(RichText::new("Originals never overwritten").size(11.0).color(EMERALD));
                    });
                });
            });
    }

    fn nav_button(&mut self, ui: &mut egui::Ui, target: Screen, label: &str) {
        let active = self.screen == target;
        let fill = if active { Color32::from_rgb(27, 45, 78) } else { Color32::TRANSPARENT };
        let text_color = if active { TEXT } else { MUTED };
        let stroke = if active { Stroke::new(1.0, ACCENT) } else { Stroke::NONE };

        let btn = egui::Button::new(RichText::new(label).size(13.5).color(text_color))
            .fill(fill)
            .stroke(stroke)
            .corner_radius(CornerRadius::same(8))
            .min_size(Vec2::new(ui.available_width(), 34.0));

        if ui.add(btn).clicked() {
            self.screen = target;
        }
    }

    fn draw_dashboard(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("SMART QUALITY ENGINE · PURE RUST").size(11.0).strong().color(ACCENT));
        ui.add_space(4.0);
        ui.label(RichText::new("Make your videos smaller.").size(30.0).strong().color(TEXT));
        ui.label(RichText::new("Keep the moments, recording dates, GPS, and HDR. Save the storage.").size(14.5).color(MUTED));
        ui.add_space(20.0);

        card_frame().show(ui, |ui| {
            ui.label(RichText::new("Input Video Path").strong().color(TEXT));
            ui.add(egui::TextEdit::singleline(&mut self.input_path).desired_width(f32::INFINITY));
            ui.add_space(10.0);
            ui.label(RichText::new("Output Video Path (never overwrites source)").strong().color(TEXT));
            ui.add(egui::TextEdit::singleline(&mut self.output_path).desired_width(f32::INFINITY));
            ui.add_space(14.0);

            ui.horizontal(|ui| {
                if ui.add_enabled(!self.is_busy, primary_btn("Analyze Video")).clicked() {
                    self.trigger_analyze();
                }
                if ui.add_enabled(!self.is_busy, secondary_btn("Estimate Savings")).clicked() {
                    self.trigger_estimate();
                }
                if ui.add_enabled(!self.is_busy, primary_btn("Start Compression")).clicked() {
                    self.trigger_compress();
                }
            });
        });

        ui.add_space(16.0);
        if let Some(est) = &self.estimate {
            card_frame().show(ui, |ui| {
                ui.label(RichText::new("Estimated Strategy").size(15.0).strong().color(TEXT));
                ui.label(RichText::new(&est.strategy.reason).color(MUTED));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("Encoder: {}", est.strategy.encoder_name)).color(ACCENT));
                    ui.separator();
                    ui.label(RichText::new(format!("Est. Savings: {:.1}%", est.estimated_savings_percent)).color(EMERALD));
                    ui.separator();
                    ui.label(RichText::new(format!("Target VMAF: {:.0}+", est.target_vmaf)).color(TEXT));
                });
            });
        }
    }

    fn draw_details(&self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Video Details").size(26.0).strong().color(TEXT));
        ui.add_space(12.0);
        if let Some(a) = &self.analysis {
            card_frame().show(ui, |ui| {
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
            card_frame().show(ui, |ui| {
                ui.label(RichText::new("No video analyzed yet. Go to Dashboard and click Analyze Video.").color(MUTED));
            });
        }
    }

    fn draw_auto(&mut self, ui: &mut egui::Ui) {
        self.mode = CompressionMode::Auto;
        ui.label(RichText::new("Smart Auto Mode").size(26.0).strong().color(TEXT));
        ui.label(RichText::new("Quality-first profile selection with automatic metadata preservation.").color(MUTED));
        ui.add_space(14.0);

        card_frame().show(ui, |ui| {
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
        ui.label(RichText::new("Manual Encoding Controls").size(26.0).strong().color(TEXT));
        ui.add_space(14.0);

        card_frame().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Codec:").strong());
                ui.radio_value(&mut self.manual_codec, CodecFamily::H264, "H.264");
                ui.radio_value(&mut self.manual_codec, CodecFamily::Hevc, "HEVC (hvc1)");
                ui.radio_value(&mut self.manual_codec, CodecFamily::Av1, "AV1");
            });
            ui.add_space(8.0);
            ui.add(egui::Slider::new(&mut self.manual_crf, 14..=36).text("CRF Quality (lower = better quality)"));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Preservation:").strong());
                ui.radio_value(&mut self.preservation_level, PreservationLevel::Full, "Full");
                ui.radio_value(&mut self.preservation_level, PreservationLevel::Compatible, "Compatible");
                ui.radio_value(&mut self.preservation_level, PreservationLevel::BestEffort, "Best effort");
            });
            ui.add_space(8.0);
            ui.checkbox(&mut self.allow_hardware, "Allow hardware acceleration");
        });
    }

    fn draw_processing(&self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Processing Pipeline").size(26.0).strong().color(TEXT));
        ui.add_space(12.0);
        card_frame().show(ui, |ui| {
            if self.is_busy {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new(&self.status_message).color(TEXT));
                });
            } else {
                ui.label(RichText::new(&self.status_message).color(EMERALD));
            }
        });
    }

    fn draw_comparison(&self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Before / After Comparison").size(26.0).strong().color(TEXT));
        ui.add_space(12.0);
        if let Some(out) = &self.last_outcome {
            let r = &out.report;
            card_frame().show(ui, |ui| {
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
            card_frame().show(ui, |ui| {
                ui.label(RichText::new("Run a compression job from Dashboard to inspect before/after results.").color(MUTED));
            });
        }
    }

    fn draw_metadata(&self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Metadata Verification Report").size(26.0).strong().color(TEXT));
        ui.add_space(12.0);
        if let Some(out) = &self.last_outcome {
            card_frame().show(ui, |ui| {
                egui::Grid::new("metadata_checks")
                    .striped(true)
                    .spacing([18.0, 10.0])
                    .show(ui, |ui| {
                        ui.label(RichText::new("FIELD").strong().color(MUTED));
                        ui.label(RichText::new("ORIGINAL").strong().color(MUTED));
                        ui.label(RichText::new("OUTPUT").strong().color(MUTED));
                        ui.label(RichText::new("STATUS").strong().color(MUTED));
                        ui.end_row();

                        for c in &out.report.checks {
                            let color = match c.status {
                                CheckStatus::Preserved => EMERALD,
                                CheckStatus::Warning | CheckStatus::Modified => AMBER,
                                CheckStatus::Missing | CheckStatus::Failed => ROSE,
                            };
                            ui.label(RichText::new(&c.field).strong().color(TEXT));
                            ui.label(c.expected.as_deref().unwrap_or("—"));
                            ui.label(c.actual.as_deref().unwrap_or("—"));
                            ui.label(RichText::new(format!("{:?}", c.status)).color(color).strong());
                            ui.end_row();
                        }
                    });
            });
        } else {
            card_frame().show(ui, |ui| {
                ui.label(RichText::new("No verification report yet. Compress a video to populate.").color(MUTED));
            });
        }
    }

    fn draw_history(&self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Compression History").size(26.0).strong().color(TEXT));
        ui.add_space(12.0);
        if self.history.is_empty() {
            card_frame().show(ui, |ui| {
                ui.label(RichText::new("No jobs completed in this session yet.").color(MUTED));
            });
        } else {
            for item in &self.history {
                card_frame().show(ui, |ui| {
                    kv_row(ui, "Job", &item.job_id);
                    kv_row(ui, "Output", &item.output_video_path);
                    kv_row(ui, "Saved", &format!("{:.1}%", item.report.savings_percent));
                });
                ui.add_space(8.0);
            }
        }
    }

    fn draw_settings(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Settings & System Capabilities").size(26.0).strong().color(TEXT));
        ui.add_space(12.0);
        card_frame().show(ui, |ui| {
            ui.checkbox(&mut self.allow_hardware, "Enable runtime hardware encoder probing");
            ui.checkbox(&mut self.include_gps, "Preserve GPS coordinates by default");
            ui.checkbox(&mut self.evaluate_quality, "Run perceptual quality check after encoding");
            ui.add_space(10.0);
            if let Some(caps) = &self.capabilities {
                ui.separator();
                ui.label(RichText::new(format!("Platform: {} ({})", caps.platform, caps.arch)).color(MUTED));
                ui.label(RichText::new(format!("Detected usable encoders: {}", caps.encoders.iter().map(|e| e.name.as_str()).collect::<Vec<_>>().join(", "))).color(TEXT));
            }
        });
    }
}

impl eframe::App for SmartCompressApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_events();
        if self.is_busy {
            ctx.request_repaint_after(std::time::Duration::from_millis(80));
        }

        self.draw_sidebar(ctx);

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(BG).inner_margin(28))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    if let Some(err) = &self.error_message {
                        egui::Frame::NONE
                            .fill(Color32::from_rgb(56, 20, 28))
                            .stroke(Stroke::new(1.0, ROSE))
                            .corner_radius(CornerRadius::same(10))
                            .inner_margin(12)
                            .show(ui, |ui| {
                                ui.label(RichText::new(err).color(ROSE));
                            });
                        ui.add_space(12.0);
                    }

                    match self.screen {
                        Screen::Dashboard => self.draw_dashboard(ui),
                        Screen::Details => self.draw_details(ui),
                        Screen::Auto => self.draw_auto(ui),
                        Screen::Manual => self.draw_manual(ui),
                        Screen::Processing => self.draw_processing(ui),
                        Screen::Comparison => self.draw_comparison(ui),
                        Screen::Metadata => self.draw_metadata(ui),
                        Screen::History => self.draw_history(ui),
                        Screen::Settings => self.draw_settings(ui),
                    }

                    ui.add_space(20.0);
                    ui.label(RichText::new(&self.status_message).size(12.0).color(MUTED));
                });
            });
    }
}

fn card_frame() -> egui::Frame {
    egui::Frame::NONE
        .fill(CARD_BG)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(18)
}

fn primary_btn(label: &str) -> egui::Button<'_> {
    egui::Button::new(RichText::new(label).color(Color32::WHITE).strong())
        .fill(ACCENT)
        .corner_radius(CornerRadius::same(8))
        .min_size(Vec2::new(130.0, 36.0))
}

fn secondary_btn(label: &str) -> egui::Button<'_> {
    egui::Button::new(RichText::new(label).color(TEXT))
        .fill(CARD_BG)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(8))
        .min_size(Vec2::new(130.0, 36.0))
}

fn kv_row(ui: &mut egui::Ui, key: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("{key}:")).strong().color(MUTED));
        ui.label(RichText::new(value).color(TEXT));
    });
    ui.add_space(4.0);
}

fn apply_obsidian_theme(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.window_fill = BG;
    visuals.panel_fill = BG;
    visuals.override_text_color = Some(TEXT);
    visuals.widgets.noninteractive.bg_fill = CARD_BG;
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
    visuals.widgets.inactive.bg_fill = Color32::from_rgb(24, 34, 52);
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(35, 50, 76);
    visuals.selection.bg_fill = ACCENT;
    ctx.set_visuals(visuals);
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("SmartCompress — Pure Rust")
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
