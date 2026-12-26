use crate::collect;
use crate::error::{CpError, Result};
use crate::events;
use crate::inventory::{self, Runner};
use crate::jobs::JobSnapshot;
use crate::naming;
use crate::qa::{self, QaReviewRecord};
use crate::qemu::{self, VmStatus};
use crate::roles::{self, Role, RoleCatalog};
use crate::ssh::{self, RunnerLiveStatus};
use crate::state::AppState;
use crate::tasker::{self, TaskerPlan, TaskerSession, TaskerState};
use crate::validate::{require_id, require_mode};
use axum::extract::{Path, State};
use axum::http::{header, HeaderValue};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use futures::stream::{self, Stream};
use rust_embed::RustEmbed;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::convert::Infallible;
use std::time::Duration;
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::StreamExt;

#[derive(RustEmbed)]
#[folder = "static/"]
struct Assets;

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/", get(index))
        .route("/index.html", get(index))
        .route("/app.css", get(css))
        .route("/app.js", get(js))
        .route("/health", get(health))
        .route("/api/health", get(health))
        .route("/api/status", get(api_status))
        .route("/api/config", get(api_config))
        .route("/api/runners", get(list_runners))
        .route("/api/runners/{name}/mode", post(set_mode))
        .route("/api/runners/{name}/vm", get(vm_status))
        .route("/api/runners/{name}/vm/start", post(vm_start))
        .route("/api/runners/{name}/vm/stop", post(vm_stop))
        .route("/api/dispatch", post(dispatch))
        .route("/api/runs", get(list_jobs))
        .route("/api/runs/{id}", get(get_job))
        .route("/api/runs/{id}/events", get(job_events))
        .route("/api/runs/{id}/report", get(job_report))
        .route("/api/collect", post(collect_runs))
        .route("/api/engagements", get(list_engagements))
        .route("/api/engagements/{id}/runs", get(list_engagement_runs))
        .route(
            "/api/engagements/{eid}/runs/{runner}/{run_id}/artifact/{name}",
            get(read_artifact),
        )
        .route(
            "/api/engagements/{eid}/runs/{runner}/{run_id}/download/{name}",
            get(download_artifact),
        )
        .route("/api/naming", get(get_naming))
        .route("/api/roles", get(get_roles).post(create_role))
        .route("/api/roles/{id}", axum::routing::put(update_role).delete(delete_role))
        .route("/api/tasker/plan", post(tasker_plan))
        .route("/api/tasker/sessions", post(tasker_start))
        .route("/api/tasker/sessions/{id}", get(tasker_get))
        .route("/api/tasker/sessions/{id}/events", get(tasker_events))
        .route("/api/tasker/sessions/{id}/dispatch", post(tasker_dispatch))
        .route("/api/tasker/sessions/{id}/stop", post(tasker_stop))
        .route("/api/qa/review", post(qa_review))
        .route("/api/qa/reviews/{engagement}", get(qa_get))
        .route("/api/qa/promote", post(qa_promote))
        .route("/api/qa/deliverable/{engagement}", get(qa_deliverable))
        .route(
            "/api/qa/deliverable/{engagement}/download",
            get(qa_deliverable_download),
        )
        .with_state(state)
}

async fn index() -> impl IntoResponse {
    Html(asset_str("index.html"))
}
async fn css() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
        asset_str("app.css"),
    )
}
async fn js() -> impl IntoResponse {
    (
        [(
            header::CONTENT_TYPE,
            "application/javascript; charset=utf-8",
        )],
        asset_str("app.js"),
    )
}

fn asset_str(name: &str) -> String {
    Assets::get(name)
        .map(|f| String::from_utf8_lossy(&f.data).into_owned())
        .unwrap_or_else(|| format!("missing asset {name}"))
}

async fn health() -> Json<Value> {
    Json(json!({"status":"ok","service":"foundry-cp"}))
}

async fn api_config(State(state): State<AppState>) -> Json<Value> {
    Json(json!({
        "engagement": state.config.engagement,
        "inventory": state.config.inventory_path,
        "roles": state.config.roles_path,
        "naming": state.config.naming_path,
        "collect_dir": state.config.collect_dir,
        "llm_base_url": state.config.llm_base_url,
        "bind": state.config.bind,
        "athena_launcher": state.config.athena_launcher,
    }))
}

#[derive(Serialize)]
struct RunnerCard {
    #[serde(flatten)]
    runner: Runner,
    live: RunnerLiveStatus,
    vm: VmStatus,
}

async fn list_runners(State(state): State<AppState>) -> Result<Json<Vec<RunnerCard>>> {
    let runners = inventory::load_inventory(&state.config.inventory_path)?;
    let mut cards = Vec::new();
    let mut handles = Vec::new();
    for runner in runners {
        let cfg = state.config.clone();
        handles.push(tokio::spawn(async move {
            let live = ssh::probe_status(&cfg, &runner).await;
            let vm = qemu::local_status(&cfg, &runner);
            RunnerCard { runner, live, vm }
        }));
    }
    for h in handles {
        cards.push(h.await.map_err(|e| CpError::Other(e.to_string()))?);
    }
    Ok(Json(cards))
}

async fn api_status(State(state): State<AppState>) -> Result<Json<Value>> {
    let runners = list_runners(State(state.clone())).await?.0;
    Ok(Json(json!({
        "health": "ok",
        "engagement": state.config.engagement,
        "runners": runners,
        "jobs": state.jobs.list().await,
    })))
}

#[derive(Deserialize)]
struct ModeBody {
    mode: String,
}

async fn set_mode(
    State(state): State<AppState>,
    Path(name): Path<String>,
    Json(body): Json<ModeBody>,
) -> Result<Json<Value>> {
    require_id("runner name", &name)?;
    require_mode(&body.mode)?;
    let runners = inventory::load_inventory(&state.config.inventory_path)?;
    let runner = inventory::find_runner(&runners, &name)?;
    let out = ssh::set_mode(&state.config, runner, &body.mode).await?;
    Ok(Json(json!({"ok": true, "output": out})))
}

async fn vm_status(State(state): State<AppState>, Path(name): Path<String>) -> Result<Json<VmStatus>> {
    let runners = inventory::load_inventory(&state.config.inventory_path)?;
    let runner = inventory::find_runner(&runners, &name)?;
    Ok(Json(qemu::local_status(&state.config, runner)))
}

async fn vm_start(State(state): State<AppState>, Path(name): Path<String>) -> Result<Json<VmStatus>> {
    let runners = inventory::load_inventory(&state.config.inventory_path)?;
    let runner = inventory::find_runner(&runners, &name)?.clone();
    Ok(Json(qemu::start_vm(&state.config, &runner).await?))
}

async fn vm_stop(State(state): State<AppState>, Path(name): Path<String>) -> Result<Json<VmStatus>> {
    let runners = inventory::load_inventory(&state.config.inventory_path)?;
    let runner = inventory::find_runner(&runners, &name)?.clone();
    Ok(Json(qemu::stop_vm(&state.config, &runner).await?))
}

#[derive(Deserialize)]
struct DispatchBody {
    runner: String,
    engagement: Option<String>,
    task: String,
}

async fn dispatch(
    State(state): State<AppState>,
    Json(body): Json<DispatchBody>,
) -> Result<Json<JobSnapshot>> {
    require_id("runner name", &body.runner)?;
    let engagement = body
        .engagement
        .unwrap_or_else(|| state.config.engagement.clone());
    require_id("engagement", &engagement)?;
    let runners = inventory::load_inventory(&state.config.inventory_path)?;
    let runner = inventory::find_runner(&runners, &body.runner)?.clone();
    let job = state
        .jobs
        .start_dispatch(state.config.clone(), runner, engagement, body.task)
        .await?;
    Ok(Json(job))
}

async fn list_jobs(State(state): State<AppState>) -> Json<Vec<JobSnapshot>> {
    Json(state.jobs.list().await)
}

async fn get_job(State(state): State<AppState>, Path(id): Path<String>) -> Result<Json<JobSnapshot>> {
    Ok(Json(state.jobs.get(&id).await?))
}

async fn job_report(State(state): State<AppState>, Path(id): Path<String>) -> Result<Json<Value>> {
    let job = state.jobs.get(&id).await?;
    Ok(Json(json!({"id": job.id, "report": job.report, "stats": job.stats})))
}

async fn job_events(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Sse<impl Stream<Item = std::result::Result<Event, Infallible>>>> {
    let (snapshot, rx) = state.jobs.subscribe(&id).await?;
    let history = snapshot.events.clone();
    let hist_stream = stream::iter(history.into_iter().map(|ev| {
        Ok(Event::default()
            .event("foundry")
            .data(serde_json::to_string(&ev).unwrap_or_else(|_| "{}".into())))
    }));
    let live = BroadcastStream::new(rx).filter_map(|msg| match msg {
        Ok(ev) => Some(Ok(Event::default()
            .event("foundry")
            .data(serde_json::to_string(&ev).unwrap_or_else(|_| "{}".into())))),
        Err(_) => None,
    });
    let stream = hist_stream.chain(live);
    Ok(Sse::new(stream).keep_alive(KeepAlive::new().interval(Duration::from_secs(10))))
}

#[derive(Deserialize)]
struct CollectBody {
    runner: String,
    run_id: Option<String>,
    engagement: Option<String>,
}

async fn collect_runs(
    State(state): State<AppState>,
    Json(body): Json<CollectBody>,
) -> Result<Json<Value>> {
    require_id("runner name", &body.runner)?;
    let engagement = body
        .engagement
        .unwrap_or_else(|| state.config.engagement.clone());
    require_id("engagement", &engagement)?;
    let run_id = body.run_id.unwrap_or_else(|| "all".into());
    if run_id != "all" {
        require_id("run id", &run_id)?;
    }
    let runners = inventory::load_inventory(&state.config.inventory_path)?;
    let runner = inventory::find_runner(&runners, &body.runner)?;
    let runs_dir = ssh::detect_runs_dir(&state.config, runner).await?;
    let dest = collect::engagement_dir(&state.config.collect_dir, &engagement)?.join(&body.runner);
    ssh::collect_tar(&state.config, runner, &runs_dir, &run_id, &dest).await?;
    Ok(Json(json!({
        "ok": true,
        "dest": dest,
        "run_id": run_id,
        "runner": body.runner,
        "engagement": engagement
    })))
}

async fn list_engagements(State(state): State<AppState>) -> Result<Json<Vec<String>>> {
    Ok(Json(collect::list_engagements(&state.config.collect_dir)?))
}

async fn list_engagement_runs(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Vec<collect::CollectedRun>>> {
    Ok(Json(collect::list_runs(&state.config.collect_dir, &id)?))
}

async fn read_artifact(
    State(state): State<AppState>,
    Path((eid, runner, run_id, name)): Path<(String, String, String, String)>,
) -> Result<Json<Value>> {
    let text = collect::read_artifact(&state.config.collect_dir, &eid, &runner, &run_id, &name)?;
    let parsed = if name == "events.jsonl" {
        Some(events::parse_jsonl(&text))
    } else {
        None
    };
    Ok(Json(json!({"name": name, "text": text, "events": parsed})))
}

async fn download_artifact(
    State(state): State<AppState>,
    Path((eid, runner, run_id, name)): Path<(String, String, String, String)>,
) -> Result<Response> {
    let text = collect::read_artifact(&state.config.collect_dir, &eid, &runner, &run_id, &name)?;
    let mut resp = text.into_response();
    resp.headers_mut().insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&format!("attachment; filename=\"{name}\""))
            .unwrap_or_else(|_| HeaderValue::from_static("attachment")),
    );
    Ok(resp)
}

fn naming_prefixes(state: &AppState) -> Result<Vec<String>> {
    Ok(naming::load_naming(&state.config.naming_path)?.role_prefixes)
}

async fn get_naming(State(state): State<AppState>) -> Result<Json<Value>> {
    let naming = naming::load_naming(&state.config.naming_path)?;
    Ok(Json(json!({
        "theme": naming.theme,
        "prefixes": naming.role_prefixes,
        "path": naming.path,
    })))
}

async fn get_roles(State(state): State<AppState>) -> Result<Json<RoleCatalog>> {
    let prefixes = naming_prefixes(&state)?;
    Ok(Json(roles::load_catalog_with_prefixes(
        &state.config.roles_path,
        &prefixes,
    )?))
}

async fn create_role(State(state): State<AppState>, Json(role): Json<Role>) -> Result<Json<RoleCatalog>> {
    let prefixes = naming_prefixes(&state)?;
    let mut catalog = roles::load_catalog_with_prefixes(&state.config.roles_path, &prefixes)?;
    roles::upsert_custom_role(&mut catalog, role, &prefixes)?;
    roles::save_catalog_with_prefixes(&state.config.roles_write_path, &catalog, &prefixes)?;
    Ok(Json(catalog))
}

async fn update_role(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(mut role): Json<Role>,
) -> Result<Json<RoleCatalog>> {
    require_id("role id", &id)?;
    role.id = id;
    let prefixes = naming_prefixes(&state)?;
    let mut catalog = roles::load_catalog_with_prefixes(&state.config.roles_path, &prefixes)?;
    if catalog.roles.iter().any(|r| r.id == role.id) {
        return Err(CpError::validation(
            "built-in roles are edited by copying config/roles.yaml and changing enabled/parameters there",
        ));
    }
    roles::upsert_custom_role(&mut catalog, role, &prefixes)?;
    roles::save_catalog_with_prefixes(&state.config.roles_write_path, &catalog, &prefixes)?;
    Ok(Json(catalog))
}

async fn delete_role(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<RoleCatalog>> {
    let prefixes = naming_prefixes(&state)?;
    let mut catalog = roles::load_catalog_with_prefixes(&state.config.roles_path, &prefixes)?;
    roles::delete_custom_role(&mut catalog, &id)?;
    roles::save_catalog_with_prefixes(&state.config.roles_write_path, &catalog, &prefixes)?;
    Ok(Json(catalog))
}

#[derive(Deserialize)]
struct TaskerPlanBody {
    objective: String,
    targets: Vec<String>,
    constraints: Option<String>,
    engagement: Option<String>,
}

async fn tasker_plan(
    State(state): State<AppState>,
    Json(body): Json<TaskerPlanBody>,
) -> Result<Json<TaskerPlan>> {
    let engagement = body
        .engagement
        .unwrap_or_else(|| state.config.engagement.clone());
    let catalog = roles::load_catalog(&state.config.roles_path)?;
    let runners = inventory::load_inventory(&state.config.inventory_path)?;
    let plan = tasker::plan_once(
        state.llm.as_ref(),
        &body.objective,
        &body.targets,
        body.constraints.as_deref().unwrap_or(""),
        &engagement,
        &catalog,
        &runners,
        None,
    )
    .await?;
    Ok(Json(plan))
}

#[derive(Deserialize)]
struct TaskerStartBody {
    objective: String,
    targets: Vec<String>,
    constraints: Option<String>,
    engagement: Option<String>,
    autonomous: Option<bool>,
    max_iterations: Option<u32>,
}

async fn tasker_start(
    State(state): State<AppState>,
    Json(body): Json<TaskerStartBody>,
) -> Result<Json<TaskerSession>> {
    let engagement = body
        .engagement
        .unwrap_or_else(|| state.config.engagement.clone());
    require_id("engagement", &engagement)?;
    let id = tasker::new_session_id();
    let session = TaskerSession {
        id: id.clone(),
        engagement: engagement.clone(),
        objective: body.objective.clone(),
        targets: body.targets.clone(),
        constraints: body.constraints.clone().unwrap_or_default(),
        autonomous: body.autonomous.unwrap_or(false),
        max_iterations: body.max_iterations.unwrap_or(3).clamp(1, 12),
        iteration: 0,
        state: TaskerState::Planning,
        plan: None,
        history: Vec::new(),
        error: None,
    };
    state.tasker.insert(session.clone()).await;
    let state2 = state.clone();
    let run_id = id.clone();
    tokio::spawn(async move {
        if let Err(e) = run_tasker_session(state2.clone(), run_id.clone()).await {
            state2.tasker.set_error(&run_id, e.to_string()).await;
        }
    });
    Ok(Json(session))
}

async fn tasker_get(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<TaskerSession>> {
    Ok(Json(state.tasker.get(&id).await?))
}

async fn tasker_events(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Sse<impl Stream<Item = std::result::Result<Event, Infallible>>>> {
    let (session, rx) = state.tasker.subscribe(&id).await?;
    let history = session.history.clone();
    let hist_stream = stream::iter(history.into_iter().map(|ev| {
        Ok(Event::default()
            .event("tasker")
            .data(serde_json::to_string(&ev).unwrap_or_else(|_| "{}".into())))
    }));
    let live = BroadcastStream::new(rx).filter_map(|msg| match msg {
        Ok(ev) => Some(Ok(Event::default()
            .event("tasker")
            .data(serde_json::to_string(&ev).unwrap_or_else(|_| "{}".into())))),
        Err(_) => None,
    });
    Ok(Sse::new(hist_stream.chain(live)).keep_alive(KeepAlive::new().interval(Duration::from_secs(10))))
}

#[derive(Deserialize)]
struct TaskerDispatchBody {
    tasks: Option<Vec<tasker::PlannedTask>>,
}

async fn tasker_dispatch(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<TaskerDispatchBody>,
) -> Result<Json<TaskerSession>> {
    let session = state.tasker.get(&id).await?;
    if session.state != TaskerState::AwaitingApproval && session.state != TaskerState::Planning {
        return Err(CpError::Conflict(
            "session is not awaiting approval".into(),
        ));
    }
    let tasks = body
        .tasks
        .or_else(|| session.plan.clone().map(|p| p.tasks))
        .unwrap_or_default();
    dispatch_planned(&state, &session, &tasks).await?;
    Ok(Json(state.tasker.get(&id).await?))
}

async fn tasker_stop(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<TaskerSession>> {
    Ok(Json(state.tasker.cancel(&id).await?))
}

async fn run_tasker_session(state: AppState, id: String) -> Result<()> {
    let session = state.tasker.get(&id).await?;
    state
        .tasker
        .push_event(
            &id,
            tasker::TaskerEvent {
                at: chrono::Utc::now().to_rfc3339(),
                state: TaskerState::Planning,
                message: "Tasker is planning role-scoped tasks".into(),
                detail: None,
            },
        )
        .await;
    let catalog = roles::load_catalog(&state.config.roles_path)?;
    let runners = inventory::load_inventory(&state.config.inventory_path)?;
    let plan = tasker::plan_once(
        state.llm.as_ref(),
        &session.objective,
        &session.targets,
        &session.constraints,
        &session.engagement,
        &catalog,
        &runners,
        None,
    )
    .await?;
    if session.autonomous {
        state
            .tasker
            .update_plan(&id, plan.clone(), TaskerState::Running)
            .await?;
        autonomous_loop(state, id, plan).await
    } else {
        state
            .tasker
            .update_plan(&id, plan.clone(), TaskerState::AwaitingApproval)
            .await?;
        state
            .tasker
            .push_event(
                &id,
                tasker::TaskerEvent {
                    at: chrono::Utc::now().to_rfc3339(),
                    state: TaskerState::AwaitingApproval,
                    message: "Plan ready for operator review".into(),
                    detail: serde_json::to_value(&plan).ok(),
                },
            )
            .await;
        Ok(())
    }
}

async fn autonomous_loop(state: AppState, id: String, mut plan: TaskerPlan) -> Result<()> {
    loop {
        if state.tasker.cancelled_flag(&id).await {
            return Ok(());
        }
        let session = state.tasker.get(&id).await?;
        if session.iteration >= session.max_iterations {
            state
                .tasker
                .push_event(
                    &id,
                    tasker::TaskerEvent {
                        at: chrono::Utc::now().to_rfc3339(),
                        state: TaskerState::Completed,
                        message: "Reached max Tasker iterations".into(),
                        detail: None,
                    },
                )
                .await;
            return Ok(());
        }
        if plan.complete || plan.tasks.is_empty() {
            state
                .tasker
                .push_event(
                    &id,
                    tasker::TaskerEvent {
                        at: chrono::Utc::now().to_rfc3339(),
                        state: TaskerState::Completed,
                        message: plan.summary.clone(),
                        detail: None,
                    },
                )
                .await;
            return Ok(());
        }
        dispatch_planned(&state, &session, &plan.tasks).await?;
        wait_for_runner_jobs(&state, &plan.tasks).await?;
        collect_planned(&state, &session, &plan.tasks).await?;
        let prior = summarize_collected(&state, &session.engagement)?;
        let catalog = roles::load_catalog(&state.config.roles_path)?;
        let runners = inventory::load_inventory(&state.config.inventory_path)?;
        plan = tasker::plan_once(
            state.llm.as_ref(),
            &session.objective,
            &session.targets,
            &session.constraints,
            &session.engagement,
            &catalog,
            &runners,
            Some(&prior),
        )
        .await?;
        state
            .tasker
            .update_plan(&id, plan.clone(), TaskerState::Deciding)
            .await?;
        state
            .tasker
            .push_event(
                &id,
                tasker::TaskerEvent {
                    at: chrono::Utc::now().to_rfc3339(),
                    state: TaskerState::Deciding,
                    message: plan.summary.clone(),
                    detail: serde_json::to_value(&plan).ok(),
                },
            )
            .await;
        state.tasker.bump_iteration(&id).await;
        if plan.complete {
            state
                .tasker
                .push_event(
                    &id,
                    tasker::TaskerEvent {
                        at: chrono::Utc::now().to_rfc3339(),
                        state: TaskerState::Completed,
                        message: "Tasker marked the objective complete".into(),
                        detail: None,
                    },
                )
                .await;
            return Ok(());
        }
    }
}

async fn dispatch_planned(
    state: &AppState,
    session: &TaskerSession,
    tasks: &[tasker::PlannedTask],
) -> Result<()> {
    let runners = inventory::load_inventory(&state.config.inventory_path)?;
    state
        .tasker
        .push_event(
            &session.id,
            tasker::TaskerEvent {
                at: chrono::Utc::now().to_rfc3339(),
                state: TaskerState::Running,
                message: format!("Dispatching {} task(s)", tasks.len()),
                detail: None,
            },
        )
        .await;
    for task in tasks {
        let runner = inventory::find_runner(&runners, &task.runner)?.clone();
        let live = ssh::probe_status(&state.config, &runner).await;
        if live.mode.as_deref() != Some("bot") {
            return Err(CpError::Conflict(format!(
                "runner {} must be in bot mode before Tasker dispatch",
                runner.name
            )));
        }
        state
            .jobs
            .start_dispatch(
                state.config.clone(),
                runner,
                session.engagement.clone(),
                task.prompt.clone(),
            )
            .await?;
    }
    Ok(())
}

async fn wait_for_runner_jobs(state: &AppState, tasks: &[tasker::PlannedTask]) -> Result<()> {
    let names: Vec<_> = tasks.iter().map(|t| t.runner.clone()).collect();
    for _ in 0..600 {
        let jobs = state.jobs.list().await;
        let pending = jobs.iter().any(|j| {
            names.contains(&j.runner)
                && matches!(j.status, crate::jobs::JobStatus::Running | crate::jobs::JobStatus::Queued)
        });
        if !pending {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    Err(CpError::Other("timed out waiting for dispatched jobs".into()))
}

async fn collect_planned(
    state: &AppState,
    session: &TaskerSession,
    tasks: &[tasker::PlannedTask],
) -> Result<()> {
    let runners = inventory::load_inventory(&state.config.inventory_path)?;
    for task in tasks {
        let runner = inventory::find_runner(&runners, &task.runner)?;
        if let Ok(runs_dir) = ssh::detect_runs_dir(&state.config, runner).await {
            let dest =
                collect::engagement_dir(&state.config.collect_dir, &session.engagement)?.join(&runner.name);
            let _ = ssh::collect_tar(&state.config, runner, &runs_dir, "all", &dest).await;
        }
    }
    state
        .tasker
        .push_event(
            &session.id,
            tasker::TaskerEvent {
                at: chrono::Utc::now().to_rfc3339(),
                state: TaskerState::Collecting,
                message: "Collected runner artifacts".into(),
                detail: None,
            },
        )
        .await;
    Ok(())
}

fn summarize_collected(state: &AppState, engagement: &str) -> Result<String> {
    let runs = collect::list_runs(&state.config.collect_dir, engagement)?;
    let mut out = String::new();
    for run in runs {
        out.push_str(&format!("runner={} run={}\n", run.runner, run.run_id));
        if let Ok(report) =
            collect::read_artifact(&state.config.collect_dir, engagement, &run.runner, &run.run_id, "report.md")
        {
            out.push_str(&report.chars().take(4000).collect::<String>());
            out.push('\n');
        }
    }
    Ok(out)
}

#[derive(Deserialize)]
struct QaReviewBody {
    engagement: String,
}

async fn qa_review(
    State(state): State<AppState>,
    Json(body): Json<QaReviewBody>,
) -> Result<Json<QaReviewRecord>> {
    let record =
        qa::review_engagement(state.llm.as_ref(), &state.config.collect_dir, &body.engagement).await?;
    Ok(Json(record))
}

async fn qa_get(
    State(state): State<AppState>,
    Path(engagement): Path<String>,
) -> Result<Json<Value>> {
    require_id("engagement", &engagement)?;
    match qa::load_review(&state.config.collect_dir, &engagement) {
        Ok(review) => Ok(Json(serde_json::to_value(review)?)),
        Err(_) => Ok(Json(json!({"engagement": engagement, "review": null}))),
    }
}

#[derive(Deserialize)]
struct QaPromoteBody {
    engagement: String,
    confirm: bool,
}

async fn qa_promote(
    State(state): State<AppState>,
    Json(body): Json<QaPromoteBody>,
) -> Result<Json<QaReviewRecord>> {
    Ok(Json(qa::promote(
        &state.config.collect_dir,
        &body.engagement,
        body.confirm,
    )?))
}

async fn qa_deliverable(
    State(state): State<AppState>,
    Path(engagement): Path<String>,
) -> Result<Json<Value>> {
    require_id("engagement", &engagement)?;
    let path = collect::deliverables_dir(&state.config.collect_dir, &engagement)?.join("report.md");
    if !path.is_file() {
        return Ok(Json(json!({"engagement": engagement, "report": null})));
    }
    let text = std::fs::read_to_string(path)?;
    Ok(Json(json!({"engagement": engagement, "report": text})))
}

async fn qa_deliverable_download(
    State(state): State<AppState>,
    Path(engagement): Path<String>,
) -> Result<Response> {
    require_id("engagement", &engagement)?;
    let path = collect::deliverables_dir(&state.config.collect_dir, &engagement)?.join("report.md");
    if !path.is_file() {
        return Err(CpError::not_found("no L3 deliverable yet"));
    }
    let text = std::fs::read_to_string(path)?;
    let mut resp = text.into_response();
    resp.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/markdown; charset=utf-8"),
    );
    resp.headers_mut().insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static("attachment; filename=\"report.md\""),
    );
    Ok(resp)
}

