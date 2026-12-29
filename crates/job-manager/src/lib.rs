use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Error)]
pub enum JobError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Job not found: {0}")]
    NotFound(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobStatus {
    Pending,
    Analyzing,
    ExtractingMetadata,
    Encoding,
    RestoringMetadata,
    Verifying,
    Completed,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobRecord {
    pub id: String,
    pub source_path: String,
    pub output_path: String,
    pub workspace_dir: String,
    pub status: JobStatus,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub error: Option<String>,
}

pub struct JobWorkspace {
    pub dir: PathBuf,
    pub temp_output: PathBuf,
    pub manifest_path: PathBuf,
    pub verification_path: PathBuf,
}

impl JobWorkspace {
    pub fn create(base_dir: &Path, job_id: &str, ext: &str) -> Result<Self, JobError> {
        let dir = base_dir.join("jobs").join(job_id);
        std::fs::create_dir_all(&dir)?;
        Ok(Self {
            temp_output: dir.join(format!("output_temp.{}", ext)),
            manifest_path: dir.join("metadata.json"),
            verification_path: dir.join("verification.json"),
            dir,
        })
    }

    pub fn cleanup(&self) -> Result<(), JobError> {
        if self.temp_output.exists() {
            let _ = std::fs::remove_file(&self.temp_output);
        }
        Ok(())
    }
}

#[derive(Default)]
pub struct JobManager {
    jobs: Mutex<HashMap<String, JobRecord>>,
    cancel_flags: Mutex<HashMap<String, Arc<AtomicBool>>>,
}

impl JobManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn create_job(&self, source_path: &Path, output_path: &Path, workspace_dir: &Path) -> JobRecord {
        let id = format!("job_{}", Uuid::new_v4().simple());
        let now = Utc::now();
        let record = JobRecord {
            id: id.clone(),
            source_path: source_path.display().to_string(),
            output_path: output_path.display().to_string(),
            workspace_dir: workspace_dir.display().to_string(),
            status: JobStatus::Pending,
            created_at: now,
            updated_at: now,
            error: None,
        };
        if let Ok(mut jobs) = self.jobs.lock() {
            jobs.insert(id.clone(), record.clone());
        }
        if let Ok(mut flags) = self.cancel_flags.lock() {
            flags.insert(id, Arc::new(AtomicBool::new(false)));
        }
        record
    }

    pub fn update_status(&self, job_id: &str, status: JobStatus, error: Option<String>) {
        if let Ok(mut jobs) = self.jobs.lock() {
            if let Some(job) = jobs.get_mut(job_id) {
                job.status = status;
                job.updated_at = Utc::now();
                job.error = error;
            }
        }
    }

    pub fn cancel_token(&self, job_id: &str) -> Option<Arc<AtomicBool>> {
        self.cancel_flags.lock().ok()?.get(job_id).cloned()
    }

    pub fn cancel_job(&self, job_id: &str) -> Result<(), JobError> {
        let flag = self
            .cancel_token(job_id)
            .ok_or_else(|| JobError::NotFound(job_id.to_string()))?;
        flag.store(true, Ordering::Relaxed);
        self.update_status(job_id, JobStatus::Cancelled, None);
        Ok(())
    }

    pub fn cancel_all(&self) {
        if let Ok(flags) = self.cancel_flags.lock() {
            for flag in flags.values() {
                flag.store(true, Ordering::Relaxed);
            }
        }
        if let Ok(mut jobs) = self.jobs.lock() {
            for job in jobs.values_mut() {
                if !matches!(job.status, JobStatus::Completed | JobStatus::Failed | JobStatus::Cancelled) {
                    job.status = JobStatus::Cancelled;
                    job.updated_at = Utc::now();
                }
            }
        }
    }

    pub fn list_jobs(&self) -> Vec<JobRecord> {
        self.jobs
            .lock()
            .map(|jobs| jobs.values().cloned().collect())
            .unwrap_or_default()
    }
}
