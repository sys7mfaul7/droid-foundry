use crate::error::{CpError, Result};
use crate::inventory::Runner;
use crate::llm::{extract_json_object, ChatMessage, LlmClient};
use crate::roles::RoleCatalog;
use crate::validate::require_id;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::{broadcast, RwLock};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PlannedTask {
    pub role: String,
    pub runner: String,
    pub prompt: String,
    pub rationale: String,
    pub constraints: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TaskerPlan {
    pub summary: String,
    pub complete: bool,
    pub tasks: Vec<PlannedTask>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TaskerState {
    Planning,
    AwaitingApproval,
    Running,
    Collecting,
    Deciding,
    Completed,
    Cancelled,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskerEvent {
    pub at: String,
    pub state: TaskerState,
    pub message: String,
    pub detail: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskerSession {
    pub id: String,
    pub engagement: String,
    pub objective: String,
    pub targets: Vec<String>,
    pub constraints: String,
    pub autonomous: bool,
    pub max_iterations: u32,
    pub iteration: u32,
    pub state: TaskerState,
    pub plan: Option<TaskerPlan>,
    pub history: Vec<TaskerEvent>,
    pub error: Option<String>,
}

#[derive(Clone, Default)]
pub struct TaskerStore {
    inner: Arc<RwLock<HashMap<String, TaskerSessionInner>>>,
}

struct TaskerSessionInner {
    session: TaskerSession,
    tx: broadcast::Sender<TaskerEvent>,
    cancel: Arc<tokio::sync::Notify>,
}

impl TaskerStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub async fn get(&self, id: &str) -> Result<TaskerSession> {
        require_id("session id", id)?;
        let guard = self.inner.read().await;
        guard
            .get(id)
            .map(|s| s.session.clone())
            .ok_or_else(|| CpError::not_found(format!("unknown tasker session: {id}")))
    }

    pub async fn subscribe(
        &self,
        id: &str,
    ) -> Result<(TaskerSession, broadcast::Receiver<TaskerEvent>)> {
        require_id("session id", id)?;
        let guard = self.inner.read().await;
        let s = guard
            .get(id)
            .ok_or_else(|| CpError::not_found(format!("unknown tasker session: {id}")))?;
        Ok((s.session.clone(), s.tx.subscribe()))
    }

    pub async fn cancel(&self, id: &str) -> Result<TaskerSession> {
        require_id("session id", id)?;
        let mut guard = self.inner.write().await;
        let s = guard
            .get_mut(id)
            .ok_or_else(|| CpError::not_found(format!("unknown tasker session: {id}")))?;
        s.session.state = TaskerState::Cancelled;
        s.cancel.notify_waiters();
        let ev = TaskerEvent {
            at: Utc::now().to_rfc3339(),
            state: TaskerState::Cancelled,
            message: "operator cancelled the Tasker loop".into(),
            detail: None,
        };
        s.session.history.push(ev.clone());
        let _ = s.tx.send(ev);
        Ok(s.session.clone())
    }

    pub async fn insert(&self, session: TaskerSession) -> broadcast::Sender<TaskerEvent> {
        let (tx, _) = broadcast::channel(128);
        let id = session.id.clone();
        let mut guard = self.inner.write().await;
        guard.insert(
            id,
            TaskerSessionInner {
                session,
                tx: tx.clone(),
                cancel: Arc::new(tokio::sync::Notify::new()),
            },
        );
        tx
    }

    pub async fn update_plan(&self, id: &str, plan: TaskerPlan, state: TaskerState) -> Result<()> {
        let mut guard = self.inner.write().await;
        let s = guard
            .get_mut(id)
            .ok_or_else(|| CpError::not_found(format!("unknown tasker session: {id}")))?;
        s.session.plan = Some(plan);
        s.session.state = state;
        Ok(())
    }

    pub async fn push_event(&self, id: &str, event: TaskerEvent) {
        let mut guard = self.inner.write().await;
        if let Some(s) = guard.get_mut(id) {
            s.session.state = event.state.clone();
            s.session.history.push(event.clone());
            let _ = s.tx.send(event);
        }
    }

    pub async fn set_error(&self, id: &str, error: String) {
        let mut guard = self.inner.write().await;
        if let Some(s) = guard.get_mut(id) {
            s.session.state = TaskerState::Failed;
            s.session.error = Some(error);
        }
    }

    pub async fn cancelled_flag(&self, id: &str) -> bool {
        let guard = self.inner.read().await;
        guard
            .get(id)
            .map(|s| s.session.state == TaskerState::Cancelled)
            .unwrap_or(true)
    }

    pub async fn bump_iteration(&self, id: &str) {
        let mut guard = self.inner.write().await;
        if let Some(s) = guard.get_mut(id) {
            s.session.iteration += 1;
        }
    }
}

pub fn new_session_id() -> String {
    Uuid::new_v4().simple().to_string()
}

pub fn planner_messages(
    objective: &str,
    targets: &[String],
    constraints: &str,
    engagement: &str,
    catalog: &RoleCatalog,
    runners: &[Runner],
    prior: Option<&str>,
) -> Vec<ChatMessage> {
    let roles: Vec<Value> = catalog
        .enabled_roles()
        .into_iter()
        .map(|r| {
            serde_json::json!({
                "id": r.id,
                "display_name": r.display_name,
                "droid_prefix": r.droid_prefix,
                "scope": r.scope,
                "network_policy": r.network_policy,
                "airgap": r.airgap,
                "allowed_tools": r.allowed_tools,
            })
        })
        .collect();
    let runner_view: Vec<Value> = runners
        .iter()
        .map(|r| {
            serde_json::json!({
                "name": r.name,
                "role": r.role,
                "notes": r.notes,
            })
        })
        .collect();
    let system = "You are the droid-foundry Tasker. Decompose an operator objective into role-scoped lab tasks. \
Stay strictly inside the provided targets and constraints. Do not invent out-of-scope targets. \
Do not dispatch the air-gapped malware role over the network. \
Reply with a single JSON object only, no markdown, matching: \
{\"summary\": string, \"complete\": bool, \"tasks\": [{\"role\": string, \"runner\": string, \"prompt\": string, \"rationale\": string, \"constraints\": string}]}. \
Each prompt must restate in-scope targets and constraints. If prior results already satisfy the objective, set complete=true and tasks=[].";
    let mut user = format!(
        "engagement: {engagement}\nobjective: {objective}\ntargets: {}\nconstraints: {constraints}\nroles: {}\nrunners: {}\n",
        serde_json::to_string(targets).unwrap_or_else(|_| "[]".into()),
        serde_json::to_string(&roles).unwrap_or_else(|_| "[]".into()),
        serde_json::to_string(&runner_view).unwrap_or_else(|_| "[]".into()),
    );
    if let Some(prior) = prior {
        user.push_str("prior_results:\n");
        user.push_str(prior);
    }
    vec![
        ChatMessage {
            role: "system".into(),
            content: system.into(),
        },
        ChatMessage {
            role: "user".into(),
            content: user,
        },
    ]
}

pub fn parse_plan(text: &str, catalog: &RoleCatalog, runners: &[Runner]) -> Result<TaskerPlan> {
    let v = extract_json_object(text)?;
    let summary = v
        .get("summary")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let complete = v.get("complete").and_then(Value::as_bool).unwrap_or(false);
    let mut tasks = Vec::new();
    if let Some(arr) = v.get("tasks").and_then(Value::as_array) {
        for item in arr {
            let role = item
                .get("role")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let runner = item
                .get("runner")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let prompt = item
                .get("prompt")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let rationale = item
                .get("rationale")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let constraints = item
                .get("constraints")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            if prompt.trim().is_empty() {
                return Err(CpError::validation("planned task is missing a prompt"));
            }
            require_id("planned role", &role)?;
            require_id("planned runner", &runner)?;
            if catalog.find(&role).is_none() {
                return Err(CpError::validation(format!(
                    "planned role {role} is not in the catalog"
                )));
            }
            if !runners.iter().any(|r| r.name == runner) {
                return Err(CpError::validation(format!(
                    "planned runner {runner} is not in inventory"
                )));
            }
            tasks.push(PlannedTask {
                role,
                runner,
                prompt,
                rationale,
                constraints,
            });
        }
    }
    Ok(TaskerPlan {
        summary,
        complete,
        tasks,
    })
}

#[allow(clippy::too_many_arguments)]
pub async fn plan_once(
    llm: &dyn LlmClient,
    objective: &str,
    targets: &[String],
    constraints: &str,
    engagement: &str,
    catalog: &RoleCatalog,
    runners: &[Runner],
    prior: Option<&str>,
) -> Result<TaskerPlan> {
    require_id("engagement", engagement)?;
    if objective.trim().is_empty() {
        return Err(CpError::validation("objective is required"));
    }
    let messages = planner_messages(
        objective,
        targets,
        constraints,
        engagement,
        catalog,
        runners,
        prior,
    );
    let text = llm
        .complete("tasker-reasoning", "local", &messages)
        .await?;
    parse_plan(&text, catalog, runners)
}

/// Pure state-machine helper used by the autonomous loop and unit tests.
pub fn next_state(current: &TaskerState, event: &str) -> TaskerState {
    match (current, event) {
        (TaskerState::Planning, "planned") => TaskerState::AwaitingApproval,
        (TaskerState::Planning, "auto") => TaskerState::Running,
        (TaskerState::AwaitingApproval, "dispatch") => TaskerState::Running,
        (TaskerState::Running, "dispatched") => TaskerState::Collecting,
        (TaskerState::Collecting, "collected") => TaskerState::Deciding,
        (TaskerState::Deciding, "followup") => TaskerState::Planning,
        (TaskerState::Deciding, "complete") => TaskerState::Completed,
        (_, "cancel") => TaskerState::Cancelled,
        (_, "fail") => TaskerState::Failed,
        (s, _) => s.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::parse_inventory;
    use crate::roles::load_catalog;
    use async_trait::async_trait;
    use std::path::PathBuf;
    use std::sync::Mutex;

    struct MockLlm {
        replies: Mutex<Vec<String>>,
    }

    #[async_trait]
    impl LlmClient for MockLlm {
        async fn complete(
            &self,
            _model: &str,
            _fallback: &str,
            _messages: &[ChatMessage],
        ) -> Result<String> {
            let mut replies = self.replies.lock().unwrap();
            if replies.is_empty() {
                Ok(r#"{"summary":"done","complete":true,"tasks":[]}"#.into())
            } else {
                Ok(replies.remove(0))
            }
        }
    }

    fn fixtures() -> (RoleCatalog, Vec<Runner>) {
        let catalog = load_catalog(
            &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../config/roles.example.yaml"),
        )
        .unwrap();
        let runners = parse_inventory(
            "hk-99-test opr@127.0.0.1 2226 red\nig-11 opr@127.0.0.1 2225 web-pro\n",
        )
        .unwrap();
        (catalog, runners)
    }

    #[test]
    fn parses_structured_plan() {
        let (catalog, runners) = fixtures();
        let plan = parse_plan(
            r#"{"summary":"map web","complete":false,"tasks":[{"role":"web","runner":"ig-11","prompt":"Map in-scope app endpoints","rationale":"web role","constraints":"lab only"}]}"#,
            &catalog,
            &runners,
        )
        .unwrap();
        assert_eq!(plan.tasks.len(), 1);
        assert_eq!(plan.tasks[0].runner, "ig-11");
    }

    #[test]
    fn rejects_unknown_runner_in_plan() {
        let (catalog, runners) = fixtures();
        let err = parse_plan(
            r#"{"summary":"x","complete":false,"tasks":[{"role":"web","runner":"nope","prompt":"x","rationale":"","constraints":""}]}"#,
            &catalog,
            &runners,
        )
        .unwrap_err();
        assert!(err.to_string().contains("not in inventory"));
    }

    #[test]
    fn state_machine_transitions() {
        assert_eq!(
            next_state(&TaskerState::Planning, "planned"),
            TaskerState::AwaitingApproval
        );
        assert_eq!(
            next_state(&TaskerState::AwaitingApproval, "dispatch"),
            TaskerState::Running
        );
        assert_eq!(
            next_state(&TaskerState::Deciding, "complete"),
            TaskerState::Completed
        );
        assert_eq!(
            next_state(&TaskerState::Running, "cancel"),
            TaskerState::Cancelled
        );
    }

    #[tokio::test]
    async fn planner_uses_mock_llm() {
        let (catalog, runners) = fixtures();
        let llm = MockLlm {
            replies: Mutex::new(vec![
                r#"{"summary":"plan","complete":false,"tasks":[{"role":"red","runner":"hk-99-test","prompt":"Enumerate in-scope hosts","rationale":"red role","constraints":"lab"}]}"#.into(),
            ]),
        };
        let plan = plan_once(
            &llm,
            "Assess the lab web target",
            &["10.99.0.20".into()],
            "lab only",
            "e001",
            &catalog,
            &runners,
            None,
        )
        .await
        .unwrap();
        assert_eq!(plan.tasks[0].role, "red");
    }
}
