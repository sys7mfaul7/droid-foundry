use crate::collect::{self, CollectedRun};
use crate::error::{CpError, Result};
use crate::llm::{extract_json_object, ChatMessage, LlmClient};
use crate::validate::require_id;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum QaVerdictKind {
    Approved,
    Rework,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct QaVerdict {
    pub verdict: QaVerdictKind,
    pub summary: String,
    pub evidence_completeness: String,
    pub severity_consistency: String,
    pub scope_adherence: String,
    pub reproducibility: String,
    pub rework_feedback: String,
    pub findings: Vec<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QaReviewRecord {
    pub engagement: String,
    pub reviewed_at: String,
    pub verdict: QaVerdict,
    pub runs: Vec<CollectedRun>,
    pub operator_confirmed: bool,
    pub promoted: bool,
}

pub fn parse_verdict(text: &str) -> Result<QaVerdict> {
    let v = extract_json_object(text)?;
    let verdict_s = v
        .get("verdict")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_ascii_lowercase();
    let verdict = match verdict_s.as_str() {
        "approved" | "approve" | "pass" => QaVerdictKind::Approved,
        "rework" | "rejected" | "reject" | "fail" => QaVerdictKind::Rework,
        _ => {
            return Err(CpError::validation(
                "QA verdict must be approved or rework",
            ))
        }
    };
    Ok(QaVerdict {
        verdict,
        summary: str_field(&v, "summary"),
        evidence_completeness: str_field(&v, "evidence_completeness"),
        severity_consistency: str_field(&v, "severity_consistency"),
        scope_adherence: str_field(&v, "scope_adherence"),
        reproducibility: str_field(&v, "reproducibility"),
        rework_feedback: str_field(&v, "rework_feedback"),
        findings: v
            .get("findings")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default(),
    })
}

fn str_field(v: &Value, key: &str) -> String {
    v.get(key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

pub fn review_messages(engagement: &str, artifacts: &str) -> Vec<ChatMessage> {
    let system = "You are the droid-foundry QA / reporting reviewer. \
Evaluate collected L2 artifacts for evidence completeness, severity consistency, scope adherence, and reproducibility. \
Reply with a single JSON object only: \
{\"verdict\":\"approved\"|\"rework\",\"summary\":string,\"evidence_completeness\":string,\"severity_consistency\":string,\"scope_adherence\":string,\"reproducibility\":string,\"rework_feedback\":string,\"findings\":[]}. \
Use rework when evidence is missing, severity is inconsistent, work left scope, or findings cannot be reproduced from the artifacts.";
    vec![
        ChatMessage {
            role: "system".into(),
            content: system.into(),
        },
        ChatMessage {
            role: "user".into(),
            content: format!("engagement: {engagement}\nartifacts:\n{artifacts}"),
        },
    ]
}

pub fn bundle_artifacts(collect_dir: &Path, engagement: &str) -> Result<(Vec<CollectedRun>, String)> {
    require_id("engagement", engagement)?;
    let runs = collect::list_runs(collect_dir, engagement)?;
    if runs.is_empty() {
        return Err(CpError::not_found(format!(
            "no collected L2 runs for engagement {engagement}"
        )));
    }
    let mut bundle = String::new();
    for run in &runs {
        bundle.push_str(&format!(
            "\n## runner={} run={}\n",
            run.runner, run.run_id
        ));
        for name in ["task.md", "report.md", "result.json", "events.jsonl"] {
            match collect::read_artifact(collect_dir, engagement, &run.runner, &run.run_id, name) {
                Ok(text) => {
                    let clipped: String = text.chars().take(12_000).collect();
                    bundle.push_str(&format!("\n### {name}\n{clipped}\n"));
                }
                Err(_) => bundle.push_str(&format!("\n### {name}\n(missing)\n")),
            }
        }
    }
    Ok((runs, bundle))
}

pub async fn review_engagement(
    llm: &dyn LlmClient,
    collect_dir: &Path,
    engagement: &str,
) -> Result<QaReviewRecord> {
    let (runs, bundle) = bundle_artifacts(collect_dir, engagement)?;
    let messages = review_messages(engagement, &bundle);
    let text = llm.complete("qa-report", "local", &messages).await?;
    let verdict = parse_verdict(&text)?;
    let record = QaReviewRecord {
        engagement: engagement.to_string(),
        reviewed_at: Utc::now().to_rfc3339(),
        verdict,
        runs,
        operator_confirmed: false,
        promoted: false,
    };
    save_review(collect_dir, &record)?;
    Ok(record)
}

pub fn review_path(collect_dir: &Path, engagement: &str) -> Result<std::path::PathBuf> {
    Ok(collect::deliverables_dir(collect_dir, engagement)?.join("qa-review.json"))
}

pub fn save_review(collect_dir: &Path, record: &QaReviewRecord) -> Result<()> {
    let dir = collect::deliverables_dir(collect_dir, &record.engagement)?;
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("qa-review.json");
    std::fs::write(path, serde_json::to_string_pretty(record)?)?;
    Ok(())
}

pub fn load_review(collect_dir: &Path, engagement: &str) -> Result<QaReviewRecord> {
    let path = review_path(collect_dir, engagement)?;
    let text = std::fs::read_to_string(&path).map_err(|_| {
        CpError::not_found(format!("no QA review for engagement {engagement}"))
    })?;
    Ok(serde_json::from_str(&text)?)
}

pub fn merge_report(collect_dir: &Path, engagement: &str, review: &QaReviewRecord) -> Result<String> {
    let mut md = format!(
        "# Engagement {engagement} deliverable\n\nGenerated by foundry-cp QA promotion gate.\n\n## QA summary\n\n{}\n\n",
        review.verdict.summary
    );
    md.push_str(&format!(
        "- Verdict: {:?}\n- Evidence: {}\n- Severity: {}\n- Scope: {}\n- Reproducibility: {}\n\n",
        review.verdict.verdict,
        review.verdict.evidence_completeness,
        review.verdict.severity_consistency,
        review.verdict.scope_adherence,
        review.verdict.reproducibility
    ));
    md.push_str("## Role reports\n");
    for run in &review.runs {
        md.push_str(&format!("\n### {} / {}\n\n", run.runner, run.run_id));
        match collect::read_artifact(collect_dir, engagement, &run.runner, &run.run_id, "report.md")
        {
            Ok(report) => md.push_str(&report),
            Err(_) => md.push_str("_report.md missing_\n"),
        }
        md.push('\n');
    }
    Ok(md)
}

/// L2 -> L3 promotion gate: QA approved AND operator confirmed.
pub fn promote(
    collect_dir: &Path,
    engagement: &str,
    operator_confirmed: bool,
) -> Result<QaReviewRecord> {
    require_id("engagement", engagement)?;
    if !operator_confirmed {
        return Err(CpError::validation(
            "promotion requires explicit operator confirmation",
        ));
    }
    let mut review = load_review(collect_dir, engagement)?;
    if review.verdict.verdict != QaVerdictKind::Approved {
        return Err(CpError::Conflict(
            "only QA-approved findings can be promoted to L3".into(),
        ));
    }
    let report = merge_report(collect_dir, engagement, &review)?;
    let dir = collect::deliverables_dir(collect_dir, engagement)?;
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join("report.md"), report)?;
    review.operator_confirmed = true;
    review.promoted = true;
    save_review(collect_dir, &review)?;
    Ok(review)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_approved_and_rework() {
        let a = parse_verdict(
            r#"{"verdict":"approved","summary":"ok","evidence_completeness":"complete","severity_consistency":"ok","scope_adherence":"in scope","reproducibility":"yes","rework_feedback":"","findings":[]}"#,
        )
        .unwrap();
        assert_eq!(a.verdict, QaVerdictKind::Approved);
        let r = parse_verdict("```json\n{\"verdict\":\"rework\",\"summary\":\"gaps\",\"rework_feedback\":\"add evidence\"}\n```").unwrap();
        assert_eq!(r.verdict, QaVerdictKind::Rework);
        assert!(parse_verdict("{\"verdict\":\"maybe\"}").is_err());
    }

    #[test]
    fn promotion_gate_requires_approval_and_confirm() {
        let dir = tempfile::tempdir().unwrap();
        let run = dir.path().join("e001/ig-11/run1");
        std::fs::create_dir_all(&run).unwrap();
        std::fs::write(run.join("report.md"), "# web report\nfinding\n").unwrap();
        std::fs::write(run.join("task.md"), "map app\n").unwrap();
        std::fs::write(run.join("result.json"), "{}\n").unwrap();
        std::fs::write(run.join("events.jsonl"), "\n").unwrap();

        let record = QaReviewRecord {
            engagement: "e001".into(),
            reviewed_at: "now".into(),
            verdict: QaVerdict {
                verdict: QaVerdictKind::Rework,
                summary: "needs work".into(),
                evidence_completeness: "thin".into(),
                severity_consistency: "n/a".into(),
                scope_adherence: "ok".into(),
                reproducibility: "n/a".into(),
                rework_feedback: "add evidence".into(),
                findings: vec![],
            },
            runs: collect::list_runs(dir.path(), "e001").unwrap(),
            operator_confirmed: false,
            promoted: false,
        };
        save_review(dir.path(), &record).unwrap();
        assert!(promote(dir.path(), "e001", true).is_err());

        let mut approved = record.clone();
        approved.verdict.verdict = QaVerdictKind::Approved;
        approved.verdict.summary = "ready".into();
        save_review(dir.path(), &approved).unwrap();
        assert!(promote(dir.path(), "e001", false).is_err());
        let promoted = promote(dir.path(), "e001", true).unwrap();
        assert!(promoted.promoted);
        let report = std::fs::read_to_string(dir.path().join("e001/deliverables/report.md")).unwrap();
        assert!(report.contains("web report"));
        assert!(dir.path().join("e001/deliverables/qa-review.json").is_file());
    }
}
