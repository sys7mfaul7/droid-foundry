use axum::body::Body;
use axum::http::{Request, StatusCode};
use foundry_cp::config::Config;
use foundry_cp::llm::{ChatMessage, LlmClient};
use foundry_cp::router;
use foundry_cp::state::AppState;
use foundry_cp::CpError;
use http_body_util::BodyExt;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::Arc;
use tower::ServiceExt;

struct MockLlm;

#[async_trait::async_trait]
impl LlmClient for MockLlm {
    async fn complete(
        &self,
        model: &str,
        _fallback: &str,
        _messages: &[ChatMessage],
    ) -> foundry_cp::error::Result<String> {
        if model == "qa-report" || model == "local" {
            Ok(r#"{"verdict":"approved","summary":"ready","evidence_completeness":"complete","severity_consistency":"ok","scope_adherence":"in scope","reproducibility":"yes","rework_feedback":"","findings":[]}"#.into())
        } else {
            Ok(r#"{"summary":"lab plan","complete":false,"tasks":[{"role":"web","runner":"ig-11","prompt":"Map in-scope endpoints","rationale":"web role","constraints":"lab only"}]}"#.into())
        }
    }
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn test_state() -> AppState {
    let mut cfg = Config::load_from(repo_root()).expect("config");
    let tmp = tempfile::tempdir().unwrap();
    cfg.collect_dir = tmp.path().to_path_buf();
    // Keep the temp dir alive by leaking it for the duration of the process test.
    std::mem::forget(tmp);
    cfg.roles_write_path = cfg.collect_dir.join("roles.yaml");
    AppState::with_llm(cfg, Arc::new(MockLlm))
}

async fn body_json(res: axum::response::Response) -> Value {
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap_or(json!({"raw": String::from_utf8_lossy(&bytes)}))
}

#[tokio::test]
async fn health_and_portal() {
    let app = router(test_state());
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/health")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let v = body_json(res).await;
    assert_eq!(v["status"], "ok");

    let res = app
        .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    let html = String::from_utf8_lossy(&bytes);
    assert!(html.contains("droid-foundry"));
    assert!(html.contains("FLEET CONTROL PLANE"));
    assert!(html.contains("id=\"help-btn\""));
    assert!(html.contains("id=\"help-dialog\""));
    assert!(html.contains("data-help=\"roles\""));
}

#[tokio::test]
async fn rejects_invalid_runner_and_mode() {
    let app = router(test_state());
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/runners/bad;name/mode")
                .header("content-type", "application/json")
                .body(Body::from(r#"{"mode":"bot"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);

    let res = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/runners/ig-11/mode")
                .header("content-type", "application/json")
                .body(Body::from(r#"{"mode":"root"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn qa_empty_state_is_ok() {
    let app = router(test_state());
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/qa/reviews/default")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let v = body_json(res).await;
    assert!(v["review"].is_null());

    let res = app
        .oneshot(
            Request::builder()
                .uri("/api/qa/deliverable/default")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
}

#[tokio::test]
async fn runners_error_is_json_object_not_array() {
    let mut cfg = Config::load_from(repo_root()).expect("config");
    cfg.inventory_path = repo_root().join("orchestrator/does-not-exist.conf");
    let app = router(AppState::with_llm(cfg, std::sync::Arc::new(MockLlm)));
    let res = app
        .oneshot(
            Request::builder()
                .uri("/api/runners")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
    let v = body_json(res).await;
    assert!(v
        .get("error")
        .and_then(Value::as_str)
        .unwrap()
        .contains("inventory"));
    assert!(v.as_array().is_none());
}

#[tokio::test]
async fn roles_catalog_endpoint() {
    let app = router(test_state());
    let res = app
        .oneshot(
            Request::builder()
                .uri("/api/roles")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let v = body_json(res).await;
    assert_eq!(v["schema_version"], 1);
    assert!(v["roles"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r["id"] == "red"));
}

#[tokio::test]
async fn naming_prefixes_come_from_config() {
    let app = router(test_state());
    let res = app
        .oneshot(
            Request::builder()
                .uri("/api/naming")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let v = body_json(res).await;
    let prefixes = v["prefixes"].as_array().unwrap();
    assert!(prefixes.iter().any(|p| p == "hk"));
    assert!(prefixes.iter().any(|p| p == "ig-11"));
}

#[tokio::test]
async fn tasker_plan_uses_mock_llm() {
    let app = router(test_state());
    let res = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/tasker/plan")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "objective": "Assess the lab web app",
                        "targets": ["lab-web"],
                        "constraints": "lab only",
                        "engagement": "e001"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let v = body_json(res).await;
    assert_eq!(v["tasks"][0]["runner"], "ig-11");
}

#[tokio::test]
async fn qa_review_and_promotion_gate() {
    let state = test_state();
    let run = state.config.collect_dir.join("e001/ig-11/run1");
    std::fs::create_dir_all(&run).unwrap();
    std::fs::write(run.join("task.md"), "map app\n").unwrap();
    std::fs::write(run.join("report.md"), "# findings\n").unwrap();
    std::fs::write(run.join("result.json"), "{}\n").unwrap();
    std::fs::write(run.join("events.jsonl"), "\n").unwrap();

    let app = router(state.clone());
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/qa/review")
                .header("content-type", "application/json")
                .body(Body::from(r#"{"engagement":"e001"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/qa/promote")
                .header("content-type", "application/json")
                .body(Body::from(r#"{"engagement":"e001","confirm":false}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);

    let res = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/qa/promote")
                .header("content-type", "application/json")
                .body(Body::from(r#"{"engagement":"e001","confirm":true}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert!(state
        .config
        .collect_dir
        .join("e001/deliverables/report.md")
        .is_file());
}

// silence unused import if error type is only used through trait
#[allow(dead_code)]
fn _e() -> Option<CpError> {
    None
}
