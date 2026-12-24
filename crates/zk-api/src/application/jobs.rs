//! In-memory registry of long-running device operations (jobs).
//!
//! Synchronous endpoints keep working for API clients; the dashboard
//! starts the same operations as jobs (`POST /api/v1/jobs/...`) and
//! polls `GET /api/v1/jobs/{id}` for a progress bar. Jobs are
//! ephemeral by design: they describe work in flight, not history
//! (the audit log is the history), so finished jobs are dropped
//! after [`JOB_TTL`] and a restart forgets them.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::ports::{ProgressReporter, ProgressUpdate};

/// How long a finished job stays pollable.
pub const JOB_TTL: Duration = Duration::from_secs(10 * 60);
/// Cap on retained jobs; oldest finished are evicted first.
const MAX_JOBS: usize = 100;

/// Device a job targets (`None` for scan / sync-all).
#[derive(Debug, Clone, Serialize)]
pub struct JobDevice {
    pub ip: String,
    pub port: u16,
}

/// Pollable snapshot of one job; the wire shape of
/// `GET /api/v1/jobs/{id}` and of every `POST /api/v1/jobs/...`.
#[derive(Debug, Clone, Serialize)]
pub struct JobSnapshot {
    pub id: String,
    /// `probe` | `scan` | `sync` | `backfill` | `attendance`.
    pub kind: String,
    pub device: Option<JobDevice>,
    /// `running` | `done` | `failed`.
    pub state: String,
    /// Current phase label (see [`ProgressUpdate`]).
    pub phase: String,
    /// Overall percent 0..=100, `None` while it cannot be known
    /// honestly (UI shows an indeterminate bar then).
    pub percent: Option<f64>,
    pub processed: Option<u64>,
    pub total: Option<u64>,
    pub stored: Option<u64>,
    pub message: Option<String>,
    pub started_at: String,
    pub finished_at: Option<String>,
    pub elapsed_ms: u64,
    /// Operation result on success (same shape as the synchronous
    /// endpoint's response).
    pub result: Option<serde_json::Value>,
    pub error: Option<String>,
}

struct Job {
    snapshot: JobSnapshot,
    started: Instant,
    finished: Option<Instant>,
}

/// Thread-safe job store; clone the `Arc` into worker threads.
#[derive(Default)]
pub struct JobRegistry {
    jobs: Mutex<HashMap<String, Job>>,
    order: Mutex<Vec<String>>,
    counter: AtomicU64,
}

impl JobRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Register a running job and return its id + progress sink.
    pub fn create(
        self: &Arc<Self>,
        kind: &str,
        device: Option<JobDevice>,
    ) -> (String, ProgressReporter) {
        self.evict();
        let id = format!(
            "job-{}-{}",
            zk_store::now_utc().replace(['-', ':', 'T', 'Z', '.'], ""),
            self.counter.fetch_add(1, Ordering::SeqCst) + 1
        );
        let snapshot = JobSnapshot {
            id: id.clone(),
            kind: kind.to_string(),
            device,
            state: "running".to_string(),
            phase: "queued".to_string(),
            percent: None,
            processed: None,
            total: None,
            stored: None,
            message: None,
            started_at: zk_store::now_utc(),
            finished_at: None,
            elapsed_ms: 0,
            result: None,
            error: None,
        };
        self.lock_jobs().insert(
            id.clone(),
            Job {
                snapshot,
                started: Instant::now(),
                finished: None,
            },
        );
        self.lock_order().push(id.clone());
        let registry = Arc::clone(self);
        let job_id = id.clone();
        let reporter = ProgressReporter::new(move |update| registry.apply(&job_id, update));
        (id, reporter)
    }

    fn apply(&self, id: &str, update: ProgressUpdate) {
        let mut jobs = self.lock_jobs();
        let Some(job) = jobs.get_mut(id) else {
            return;
        };
        if job.snapshot.state != "running" {
            return;
        }
        job.snapshot.phase = update.phase;
        if update.processed.is_some() {
            job.snapshot.processed = update.processed;
        }
        if update.total.is_some() {
            job.snapshot.total = update.total;
        }
        if update.stored.is_some() {
            job.snapshot.stored = update.stored;
        }
        if update.message.is_some() {
            job.snapshot.message = update.message;
        }
        job.snapshot.percent = overall_percent(&job.snapshot);
        job.snapshot.elapsed_ms = job.started.elapsed().as_millis() as u64;
    }

    /// Mark a job done with its result payload.
    pub fn complete(&self, id: &str, result: serde_json::Value) {
        self.finish(id, Some(result), None);
    }

    /// Mark a job failed with an error message.
    pub fn fail(&self, id: &str, error: String) {
        self.finish(id, None, Some(error));
    }

    fn finish(&self, id: &str, result: Option<serde_json::Value>, error: Option<String>) {
        let mut jobs = self.lock_jobs();
        let Some(job) = jobs.get_mut(id) else {
            return;
        };
        job.finished = Some(Instant::now());
        job.snapshot.elapsed_ms = job.started.elapsed().as_millis() as u64;
        job.snapshot.finished_at = Some(zk_store::now_utc());
        match error {
            None => {
                job.snapshot.state = "done".to_string();
                job.snapshot.phase = "done".to_string();
                job.snapshot.percent = Some(100.0);
                if let (Some(total), None) = (job.snapshot.total, job.snapshot.processed) {
                    job.snapshot.processed = Some(total);
                }
                job.snapshot.result = result;
            }
            Some(message) => {
                job.snapshot.state = "failed".to_string();
                job.snapshot.phase = "failed".to_string();
                job.snapshot.error = Some(message);
            }
        }
    }

    /// Snapshot of one job, if it exists and has not expired.
    pub fn get(&self, id: &str) -> Option<JobSnapshot> {
        self.evict();
        let jobs = self.lock_jobs();
        jobs.get(id).map(|job| {
            let mut snapshot = job.snapshot.clone();
            if snapshot.state == "running" {
                snapshot.elapsed_ms = job.started.elapsed().as_millis() as u64;
            }
            snapshot
        })
    }

    /// Recent jobs, newest first.
    pub fn list(&self) -> Vec<JobSnapshot> {
        self.evict();
        let order = self.lock_order().clone();
        let jobs = self.lock_jobs();
        order
            .iter()
            .rev()
            .filter_map(|id| jobs.get(id))
            .map(|job| job.snapshot.clone())
            .collect()
    }

    fn evict(&self) {
        let mut jobs = self.lock_jobs();
        let mut order = self.lock_order();
        order.retain(|id| match jobs.get(id) {
            Some(job) => match job.finished {
                Some(finished) if finished.elapsed() > JOB_TTL => {
                    jobs.remove(id);
                    false
                }
                _ => true,
            },
            None => false,
        });
        while order.len() > MAX_JOBS {
            let oldest_finished = order
                .iter()
                .position(|id| jobs.get(id).is_some_and(|job| job.finished.is_some()));
            match oldest_finished {
                Some(index) => {
                    let id = order.remove(index);
                    jobs.remove(&id);
                }
                None => break,
            }
        }
    }

    fn lock_jobs(&self) -> std::sync::MutexGuard<'_, HashMap<String, Job>> {
        self.jobs.lock().unwrap_or_else(|err| err.into_inner())
    }

    fn lock_order(&self) -> std::sync::MutexGuard<'_, Vec<String>> {
        self.order.lock().unwrap_or_else(|err| err.into_inner())
    }
}

/// Map phase + counts onto one overall percent.
///
/// Downloading dominates sync/backfill/attendance (the device
/// streams one big block), persisting is the tail; scanning and
/// sync-all are linear in their counts; probe is three steps.
/// Unknown totals yield `None` (indeterminate) except for the
/// fixed early phases, which report their small floor.
fn overall_percent(job: &JobSnapshot) -> Option<f64> {
    let frac = match (job.processed, job.total) {
        (Some(processed), Some(total)) if total > 0 => {
            Some((processed as f64 / total as f64).clamp(0.0, 1.0))
        }
        _ => None,
    };
    let percent = match job.phase.as_str() {
        "queued" => Some(0.0),
        "connecting" => Some(2.0),
        "reading_info" => Some(10.0),
        "reading_users" => match job.kind.as_str() {
            "probe" => frac.map(|f| f * 100.0).or(Some(60.0)),
            _ => Some(5.0),
        },
        "downloading" => frac.map(|f| 5.0 + f * 75.0),
        "persisting" => frac.map(|f| 80.0 + f * 19.0).or(Some(80.0)),
        "scanning" | "syncing" => frac.map(|f| f * 100.0),
        _ => job.percent,
    };
    // Never move backwards, never claim 100 before done.
    match (percent, job.percent) {
        (Some(new), Some(old)) => Some(new.max(old).min(99.0)),
        (Some(new), None) => Some(new.min(99.0)),
        (None, old) => old,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn registry() -> Arc<JobRegistry> {
        Arc::new(JobRegistry::new())
    }

    #[test]
    fn lifecycle_progress_and_completion() {
        let registry = registry();
        let (id, reporter) = registry.create(
            "backfill",
            Some(JobDevice {
                ip: "192.168.1.201".into(),
                port: 4370,
            }),
        );
        let job = registry.get(&id).unwrap();
        assert_eq!(job.state, "running");
        assert_eq!(job.phase, "queued");

        reporter.report(ProgressUpdate::phase("connecting"));
        reporter.report(ProgressUpdate::counts("downloading", 50, Some(200)));
        let job = registry.get(&id).unwrap();
        assert_eq!(job.phase, "downloading");
        assert_eq!(job.processed, Some(50));
        assert_eq!(job.total, Some(200));
        // 5 + 25% of the 75-point download span.
        assert_eq!(job.percent, Some(23.75));

        let mut update = ProgressUpdate::counts("persisting", 200, Some(200));
        update.stored = Some(180);
        reporter.report(update);
        let job = registry.get(&id).unwrap();
        assert_eq!(job.stored, Some(180));
        assert_eq!(job.percent, Some(99.0));

        registry.complete(&id, serde_json::json!({"stored": 180}));
        let job = registry.get(&id).unwrap();
        assert_eq!(job.state, "done");
        assert_eq!(job.percent, Some(100.0));
        assert_eq!(job.result.unwrap()["stored"], 180);
        assert!(job.finished_at.is_some());
    }

    #[test]
    fn unknown_total_is_indeterminate_and_failure_keeps_error() {
        let registry = registry();
        let (id, reporter) = registry.create("sync", None);
        reporter.report(ProgressUpdate::counts("downloading", 0, None));
        // processed unknown: counts() sets 0, total None -> no percent
        // beyond the connecting floor, and never a fake number.
        let job = registry.get(&id).unwrap();
        assert_eq!(job.total, None);
        registry.fail(&id, "device unreachable".into());
        let job = registry.get(&id).unwrap();
        assert_eq!(job.state, "failed");
        assert_eq!(job.error.as_deref(), Some("device unreachable"));
        // Late progress after failure is ignored.
        reporter.report(ProgressUpdate::counts("downloading", 10, Some(10)));
        assert_eq!(registry.get(&id).unwrap().phase, "failed");
    }

    #[test]
    fn scan_percent_is_linear_and_list_is_newest_first() {
        let registry = registry();
        let (first, _) = registry.create("scan", None);
        let (second, reporter) = registry.create("scan", None);
        reporter.report(ProgressUpdate::counts("scanning", 64, Some(256)));
        assert_eq!(registry.get(&second).unwrap().percent, Some(25.0));
        let list = registry.list();
        assert_eq!(list[0].id, second);
        assert_eq!(list[1].id, first);
        assert!(registry.get("job-nope").is_none());
    }
}
