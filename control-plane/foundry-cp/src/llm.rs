use crate::error::{CpError, Result};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

#[async_trait]
pub trait LlmClient: Send + Sync {
    async fn complete(&self, model: &str, fallback: &str, messages: &[ChatMessage]) -> Result<String>;
}

#[derive(Clone)]
pub struct HttpLlmClient {
    pub base_url: String,
    pub api_key: Option<String>,
    http: reqwest::Client,
}

impl HttpLlmClient {
    pub fn new(base_url: String, api_key: Option<String>) -> Self {
        Self {
            base_url: base_url.trim_end_matches('/').to_string(),
            api_key,
            http: reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(120))
                .build()
                .expect("reqwest client"),
        }
    }

    async fn complete_model(&self, model: &str, messages: &[ChatMessage]) -> Result<String> {
        let url = format!("{}/chat/completions", self.base_url);
        let mut req = self.http.post(&url).json(&json!({
            "model": model,
            "messages": messages,
            "temperature": 0.2,
        }));
        if let Some(key) = &self.api_key {
            req = req.bearer_auth(key);
        }
        let resp = req
            .send()
            .await
            .map_err(|e| CpError::Upstream(format!("LLM request failed: {e}")))?;
        let status = resp.status();
        let body: Value = resp
            .json()
            .await
            .map_err(|e| CpError::Upstream(format!("LLM response was not JSON: {e}")))?;
        if !status.is_success() {
            return Err(CpError::Upstream(format!(
                "LLM HTTP {status}: {}",
                body
            )));
        }
        body.pointer("/choices/0/message/content")
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| CpError::Upstream("LLM response missing choices[0].message.content".into()))
    }
}

#[async_trait]
impl LlmClient for HttpLlmClient {
    async fn complete(&self, model: &str, fallback: &str, messages: &[ChatMessage]) -> Result<String> {
        match self.complete_model(model, messages).await {
            Ok(text) => Ok(text),
            Err(first) => {
                if model == fallback {
                    Err(first)
                } else {
                    self.complete_model(fallback, messages).await.map_err(|second| {
                        CpError::Upstream(format!("{first}; fallback {fallback} also failed: {second}"))
                    })
                }
            }
        }
    }
}

pub fn extract_json_object(text: &str) -> Result<Value> {
    let trimmed = text.trim();
    if let Ok(v) = serde_json::from_str::<Value>(trimmed) {
        return Ok(v);
    }
    if let Some(start) = trimmed.find("```") {
        let rest = &trimmed[start + 3..];
        let rest = rest.strip_prefix("json").unwrap_or(rest);
        if let Some(end) = rest.find("```") {
            let inner = rest[..end].trim();
            if let Ok(v) = serde_json::from_str::<Value>(inner) {
                return Ok(v);
            }
        }
    }
    if let (Some(s), Some(e)) = (trimmed.find('{'), trimmed.rfind('}')) {
        if e > s {
            return serde_json::from_str(&trimmed[s..=e]).map_err(|err| {
                CpError::Upstream(format!("could not parse JSON object from model output: {err}"))
            });
        }
    }
    Err(CpError::Upstream(
        "model output did not contain a JSON object".into(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::routing::post;
    use axum::{Json, Router};
    use serde_json::json;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    use tokio::net::TcpListener;

    #[test]
    fn extracts_fenced_json() {
        let v = extract_json_object("here\n```json\n{\"ok\":true}\n```\n").unwrap();
        assert_eq!(v["ok"], true);
    }

    #[tokio::test]
    async fn http_client_falls_back_to_local() {
        let hits = Arc::new(AtomicUsize::new(0));
        let hits2 = hits.clone();
        let app = Router::new().route(
            "/v1/chat/completions",
            post(move |Json(body): Json<Value>| {
                let hits2 = hits2.clone();
                async move {
                    hits2.fetch_add(1, Ordering::SeqCst);
                    let model = body.get("model").and_then(Value::as_str).unwrap_or("");
                    if model != "local" {
                        return (
                            axum::http::StatusCode::NOT_FOUND,
                            Json(json!({"error":"model not found"})),
                        );
                    }
                    (
                        axum::http::StatusCode::OK,
                        Json(json!({
                            "choices":[{"message":{"content":"{\"ok\":true}"}}]
                        })),
                    )
                }
            }),
        );
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        let client = HttpLlmClient::new(format!("http://{addr}/v1"), None);
        let text = client
            .complete(
                "tasker-reasoning",
                "local",
                &[ChatMessage {
                    role: "user".into(),
                    content: "ping".into(),
                }],
            )
            .await
            .unwrap();
        assert!(text.contains("ok"));
        assert!(hits.load(Ordering::SeqCst) >= 2);
    }
}
