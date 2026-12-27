use anyhow::Result;
use clap::{Parser, Subcommand, ValueEnum};
use smartcompress_core::{
    analyze_video, detect_encoders, estimate_compression, extract_metadata, start_compression,
    CodecFamily, CompressionMode, CompressionRequest, JobManager, ManualOptions, PreservationLevel,
    QualityProfile,
};
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    name = "smartcompress",
    version,
    about = "SmartCompress — quality-aware, metadata-preserving video compression CLI"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Clone, Copy, ValueEnum)]
enum ProfileArg {
    MaxQuality,
    Balanced,
    MaxSavings,
}

impl From<ProfileArg> for QualityProfile {
    fn from(value: ProfileArg) -> Self {
        match value {
            ProfileArg::MaxQuality => QualityProfile::MaxQuality,
            ProfileArg::Balanced => QualityProfile::Balanced,
            ProfileArg::MaxSavings => QualityProfile::MaxSavings,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum ModeArg {
    Auto,
    Manual,
}

impl From<ModeArg> for CompressionMode {
    fn from(value: ModeArg) -> Self {
        match value {
            ModeArg::Auto => CompressionMode::Auto,
            ModeArg::Manual => CompressionMode::Manual,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum CodecArg {
    H264,
    Hevc,
    Av1,
}

impl From<CodecArg> for CodecFamily {
    fn from(value: CodecArg) -> Self {
        match value {
            CodecArg::H264 => CodecFamily::H264,
            CodecArg::Hevc => CodecFamily::Hevc,
            CodecArg::Av1 => CodecFamily::Av1,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum PreservationArg {
    Full,
    Compatible,
    BestEffort,
}

impl From<PreservationArg> for PreservationLevel {
    fn from(value: PreservationArg) -> Self {
        match value {
            PreservationArg::Full => PreservationLevel::Full,
            PreservationArg::Compatible => PreservationLevel::Compatible,
            PreservationArg::BestEffort => PreservationLevel::BestEffort,
        }
    }
}

#[derive(Subcommand)]
enum Commands {
    /// Detect installed media tools and hardware/software video encoders
    Encoders,
    /// Analyze a video file's streams and properties
    Analyze {
        input: PathBuf,
    },
    /// Extract metadata manifest from a video file
    Metadata {
        input: PathBuf,
        #[arg(long, value_enum, default_value_t = PreservationArg::Full)]
        preservation_level: PreservationArg,
    },
    /// Estimate compression strategy and output size without encoding
    Estimate {
        input: PathBuf,
        #[arg(long, value_enum, default_value_t = ProfileArg::Balanced)]
        profile: ProfileArg,
        #[arg(long, default_value_t = true)]
        hardware: bool,
    },
    /// Compress a video while preserving metadata and verifying output
    Compress {
        input: PathBuf,
        #[arg(short, long)]
        output: PathBuf,
        #[arg(long, value_enum, default_value_t = ModeArg::Auto)]
        mode: ModeArg,
        #[arg(long, value_enum, default_value_t = ProfileArg::Balanced)]
        profile: ProfileArg,
        #[arg(long, value_enum)]
        codec: Option<CodecArg>,
        #[arg(long)]
        crf: Option<u8>,
        #[arg(long)]
        bitrate_kbps: Option<u32>,
        #[arg(long)]
        preset: Option<String>,
        #[arg(long, value_enum, default_value_t = PreservationArg::Full)]
        preservation_level: PreservationArg,
        #[arg(long, default_value_t = true)]
        include_gps: bool,
        #[arg(long, default_value_t = true)]
        hardware: bool,
        #[arg(long, default_value_t = true)]
        evaluate_quality: bool,
        #[arg(long, default_value_t = 10.0)]
        quality_sample_seconds: f64,
    },
}

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    let cli = Cli::parse();
    match cli.command {
        Commands::Encoders => {
            let caps = detect_encoders()?;
            println!("{}", serde_json::to_string_pretty(&caps)?);
        }
        Commands::Analyze { input } => {
            let analysis = analyze_video(&input)?;
            println!("{}", serde_json::to_string_pretty(&analysis)?);
        }
        Commands::Metadata {
            input,
            preservation_level,
        } => {
            let manifest = extract_metadata(&input, preservation_level.into())?;
            println!("{}", serde_json::to_string_pretty(&manifest)?);
        }
        Commands::Estimate {
            input,
            profile,
            hardware,
        } => {
            let est = estimate_compression(&input, CompressionMode::Auto, profile.into(), hardware, None)?;
            println!("{}", serde_json::to_string_pretty(&est)?);
        }
        Commands::Compress {
            input,
            output,
            mode,
            profile,
            codec,
            crf,
            bitrate_kbps,
            preset,
            preservation_level,
            include_gps,
            hardware,
            evaluate_quality,
            quality_sample_seconds,
        } => {
            let mode: CompressionMode = mode.into();
            let manual = if mode == CompressionMode::Manual {
                Some(ManualOptions {
                    codec: codec.map(Into::into).unwrap_or(CodecFamily::Hevc),
                    crf,
                    target_bitrate_kbps: bitrate_kbps,
                    preset,
                    max_width: None,
                    max_height: None,
                    max_fps: None,
                    audio_bitrate_kbps: None,
                    allow_hardware_acceleration: hardware,
                })
            } else {
                None
            };

            let req = CompressionRequest {
                input_path: input,
                output_path: output,
                work_dir: None,
                mode,
                profile: profile.into(),
                preservation_level: preservation_level.into(),
                include_gps,
                allow_hardware_acceleration: hardware,
                evaluate_quality,
                quality_sample_seconds: Some(quality_sample_seconds),
                manual,
            };

            let manager = JobManager::new();
            let outcome = start_compression(&req, &manager)?;
            println!("{}", serde_json::to_string_pretty(&outcome)?);
            if !outcome.report.passed {
                std::process::exit(2);
            }
        }
    }

    Ok(())
}
