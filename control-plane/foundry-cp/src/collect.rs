use crate::error::{CpError, Result};
use crate::validate::{require_artifact_name, require_id};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CollectedRun {
    pub engagement: String,
    pub runner: String,
    pub run_id: String,
    pub path: String,
    pub artifacts: Vec<String>,
}

pub fn engagement_dir(collect_dir: &Path, engagement: &str) -> Result<PathBuf> {
    require_id("engagement", engagement)?;
    Ok(collect_dir.join(engagement))
}

pub fn run_dir(collect_dir: &Path, engagement: &str, runner: &str, run_id: &str) -> Result<PathBuf> {
    require_id("engagement", engagement)?;
    require_id("runner", runner)?;
    require_id("run id", run_id)?;
    Ok(collect_dir.join(engagement).join(runner).join(run_id))
}

pub fn list_engagements(collect_dir: &Path) -> Result<Vec<String>> {
    if !collect_dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for entry in std::fs::read_dir(collect_dir)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            let name = entry.file_name().to_string_lossy().to_string();
            if require_id("engagement", &name).is_ok() && name != "deliverables" {
                out.push(name);
            }
        }
    }
    out.sort();
    Ok(out)
}

pub fn list_runs(collect_dir: &Path, engagement: &str) -> Result<Vec<CollectedRun>> {
    let root = engagement_dir(collect_dir, engagement)?;
    let mut out = Vec::new();
    if !root.is_dir() {
        return Ok(out);
    }
    for runner_ent in std::fs::read_dir(&root)? {
        let runner_ent = runner_ent?;
        if !runner_ent.file_type()?.is_dir() {
            continue;
        }
        let runner = runner_ent.file_name().to_string_lossy().to_string();
        if runner == "deliverables" || require_id("runner", &runner).is_err() {
            continue;
        }
        for run_ent in std::fs::read_dir(runner_ent.path())? {
            let run_ent = run_ent?;
            if !run_ent.file_type()?.is_dir() {
                continue;
            }
            let run_id = run_ent.file_name().to_string_lossy().to_string();
            if require_id("run id", &run_id).is_err() {
                continue;
            }
            let mut artifacts = Vec::new();
            for art in [
                "task.md",
                "report.md",
                "result.json",
                "events.jsonl",
                "stderr.log",
                "opencode.json",
            ] {
                if run_ent.path().join(art).is_file() {
                    artifacts.push(art.to_string());
                }
            }
            out.push(CollectedRun {
                engagement: engagement.to_string(),
                runner: runner.clone(),
                run_id,
                path: run_ent.path().display().to_string(),
                artifacts,
            });
        }
    }
    out.sort_by(|a, b| (&a.runner, &a.run_id).cmp(&(&b.runner, &b.run_id)));
    Ok(out)
}

pub fn read_artifact(
    collect_dir: &Path,
    engagement: &str,
    runner: &str,
    run_id: &str,
    name: &str,
) -> Result<String> {
    let name = require_artifact_name(name)?;
    let path = run_dir(collect_dir, engagement, runner, run_id)?.join(name);
    if !path.is_file() {
        return Err(CpError::not_found(format!(
            "artifact not found: {}",
            path.display()
        )));
    }
    Ok(std::fs::read_to_string(path)?)
}

pub fn deliverables_dir(collect_dir: &Path, engagement: &str) -> Result<PathBuf> {
    Ok(engagement_dir(collect_dir, engagement)?.join("deliverables"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_collected_layout() {
        let dir = tempfile::tempdir().unwrap();
        let run = dir.path().join("e001/hk-99-test/run1");
        std::fs::create_dir_all(&run).unwrap();
        std::fs::write(run.join("report.md"), "# report\n").unwrap();
        std::fs::write(run.join("task.md"), "task\n").unwrap();
        let engagements = list_engagements(dir.path()).unwrap();
        assert_eq!(engagements, vec!["e001"]);
        let runs = list_runs(dir.path(), "e001").unwrap();
        assert_eq!(runs.len(), 1);
        assert!(runs[0].artifacts.contains(&"report.md".to_string()));
        let text = read_artifact(dir.path(), "e001", "hk-99-test", "run1", "report.md").unwrap();
        assert!(text.contains("report"));
        assert!(read_artifact(dir.path(), "e001", "hk-99-test", "run1", "../x").is_err());
    }
}
