use crate::collect;
use crate::config::Config;
use crate::error::{CpError, Result};
use crate::events::{self, EventStats, ParsedEvent};
use crate::inventory::Runner;
use crate::ssh;
use crate::validate::require_id;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::{broadcast, RwLock};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum JobStatus {
    Queued,
    Running,
    Succeeded,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobSnapshot {
    pub id: String,
    pub runner: String,
    pub engagement: String,
    pub task: String,
    pub status: JobStatus,
    pub run_id: Option<String>,
    pub runs_dir: Option<String>,
    pub report: String,
    pub error: Option<String>,
    pub stats: EventStats,
    pub events: Vec<ParsedEvent>,
    pub started_at: String,
    pub finished_at: Option<String>,
    pub exit_code: Option<i32>,
}

struct JobInner {
    snapshot: JobSnapshot,
    tx: broadcast::Sender<ParsedEvent>,
}

#[derive(Clone, Default)]
pub struct JobStore {
    inner: Arc<RwLock<HashMap<String, JobInner>>>,
}

impl JobStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub async fn list(&self) -> Vec<JobSnapshot> {
        let guard = self.inner.read().await;
        let mut jobs: Vec<_> = guard.values().map(|j| j.snapshot.clone()).collect();
        jobs.sort_by(|a, b| b.started_at.cmp(&a.started_at));
        jobs
    }

    pub async fn get(&self, id: &str) -> Result<JobSnapshot> {
        require_id("job id", id)?;
        let guard = self.inner.read().await;
        guard
            .get(id)
            .map(|j| j.snapshot.clone())
            .ok_or_else(|| CpError::not_found(format!("unknown job: {id}")))
    }

    pub async fn subscribe(&self, id: &str) -> Result<(JobSnapshot, broadcast::Receiver<ParsedEvent>)> {
        require_id("job id", id)?;
        let guard = self.inner.read().await;
        let job = guard
            .get(id)
            .ok_or_else(|| CpError::not_found(format!("unknown job: {id}")))?;
        Ok((job.snapshot.clone(), job.tx.subscribe()))
    }

    pub async fn start_dispatch(
        &self,
        cfg: Config,
        runner: Runner,
        engagement: String,
        task: String,
    ) -> Result<JobSnapshot> {
        require_id("engagement", &engagement)?;
        if task.trim().is_empty() {
            return Err(CpError::validation("task text is empty"));
        }
        let id = Uuid::new_v4().simple().to_string();
        let (tx, _) = broadcast::channel(256);
        let snapshot = JobSnapshot {
            id: id.clone(),
            runner: runner.name.clone(),
            engagement: engagement.clone(),
            task: task.clone(),
            status: JobStatus::Running,
            run_id: None,
            runs_dir: None,
            report: String::new(),
            error: None,
            stats: EventStats::default(),
            events: Vec::new(),
            started_at: Utc::now().to_rfc3339(),
            finished_at: None,
            exit_code: None,
        };
        {
            let mut guard = self.inner.write().await;
            guard.insert(
                id.clone(),
                JobInner {
                    snapshot: snapshot.clone(),
                    tx: tx.clone(),
                },
            );
        }
        let store = self.clone();
        tokio::spawn(async move {
            store.run_job(cfg, runner, id, task).await;
        });
        Ok(snapshot)
    }

    async fn run_job(&self, cfg: Config, runner: Runner, id: String, task: String) {
        let runs_dir = match ssh::detect_runs_dir(&cfg, &runner).await {
            Ok(p) => p,
            Err(e) => {
                self.fail(&id, e.to_string()).await;
                return;
            }
        };
        self.update(&id, |job| {
            job.runs_dir = Some(runs_dir.clone());
        })
        .await;

        let cfg_dispatch = cfg.clone();
        let runner_dispatch = runner.clone();
        let task_dispatch = task.clone();
        let dispatch = tokio::spawn(async move {
            ssh::dispatch_task(&cfg_dispatch, &runner_dispatch, &task_dispatch).await
        });

        let mut seen = 0usize;
        let mut run_id: Option<String> = None;
        loop {
            if run_id.is_none() {
                if let Ok(Some(newest)) = ssh::newest_run_id(&cfg, &runner, &runs_dir).await {
                    run_id = Some(newest.clone());
                    self.update(&id, |job| job.run_id = Some(newest)).await;
                }
            }
            if let Some(rid) = &run_id {
                if let Ok(text) =
                    ssh::read_remote_file(&cfg, &runner, &runs_dir, rid, "events.jsonl").await
                {
                    let parsed = events::parse_jsonl(&text);
                    if parsed.len() > seen {
                        for ev in parsed.iter().skip(seen) {
                            self.push_event(&id, ev.clone()).await;
                        }
                        seen = parsed.len();
                    }
                    let report = match ssh::read_remote_file(&cfg, &runner, &runs_dir, rid, "report.md")
                        .await
                    {
                        Ok(r) if !r.trim().is_empty() => r,
                        _ => events::report_from_events(&parsed),
                    };
                    self.update(&id, |job| {
                        job.report = report;
                        job.stats = events::stats(&parsed);
                    })
                    .await;
                }
            }
            if dispatch.is_finished() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(800)).await;
        }

        match dispatch.await {
            Ok(Ok((code, stdout, stderr))) => {
                if run_id.is_none() {
                    let printed = stdout.lines().last().unwrap_or("").trim();
                    if let Some(name) = printed.rsplit('/').next() {
                        if crate::validate::valid_id(name) {
                            run_id = Some(name.to_string());
                        }
                    }
                }
                if let Some(rid) = &run_id {
                    if let Ok(text) =
                        ssh::read_remote_file(&cfg, &runner, &runs_dir, rid, "events.jsonl").await
                    {
                        let parsed = events::parse_jsonl(&text);
                        if parsed.len() > seen {
                            for ev in parsed.iter().skip(seen) {
                                self.push_event(&id, ev.clone()).await;
                            }
                        }
                        let report =
                            match ssh::read_remote_file(&cfg, &runner, &runs_dir, rid, "report.md")
                                .await
                            {
                                Ok(r) if !r.trim().is_empty() => r,
                                _ => events::report_from_events(&parsed),
                            };
                        self.update(&id, |job| {
                            job.report = report;
                            job.stats = events::stats(&parsed);
                            job.run_id = Some(rid.clone());
                        })
                        .await;
                    }
                    let dest_engagement = {
                        let guard = self.inner.read().await;
                        guard
                            .get(&id)
                            .map(|j| j.snapshot.engagement.clone())
                            .unwrap_or_else(|| cfg.engagement.clone())
                    };
                    if let Ok(dest) = collect::run_dir(
                        &cfg.collect_dir,
                        &dest_engagement,
                        &runner.name,
                        rid,
                    ) {
                        if let Some(parent) = dest.parent() {
                            let _ = std::fs::create_dir_all(parent);
                        }
                        let _ = ssh::collect_tar(&cfg, &runner, &runs_dir, rid, dest.parent().unwrap())
                            .await;
                    }
                }
                self.update(&id, |job| {
                    job.exit_code = Some(code);
                    job.finished_at = Some(Utc::now().to_rfc3339());
                    if code == 0 {
                        job.status = JobStatus::Succeeded;
                    } else {
                        job.status = JobStatus::Failed;
                        job.error = Some(if stderr.trim().is_empty() {
                            format!("runner-exec exited {code}")
                        } else {
                            stderr
                        });
                    }
                })
                .await;
            }
            Ok(Err(e)) => self.fail(&id, e.to_string()).await,
            Err(e) => self.fail(&id, e.to_string()).await,
        }
    }

    async fn push_event(&self, id: &str, ev: ParsedEvent) {
        let mut guard = self.inner.write().await;
        if let Some(job) = guard.get_mut(id) {
            let _ = job.tx.send(ev.clone());
            job.snapshot.events.push(ev);
            job.snapshot.stats = events::stats(&job.snapshot.events);
        }
    }

    async fn update<F: FnOnce(&mut JobSnapshot)>(&self, id: &str, f: F) {
        let mut guard = self.inner.write().await;
        if let Some(job) = guard.get_mut(id) {
            f(&mut job.snapshot);
        }
    }

    async fn fail(&self, id: &str, error: String) {
        self.update(id, |job| {
            job.status = JobStatus::Failed;
            job.error = Some(error);
            job.finished_at = Some(Utc::now().to_rfc3339());
        })
        .await;
    }
}
